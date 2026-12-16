import assert from 'node:assert/strict';
import test from 'node:test';
import { createMachine } from '../src/app/machineTypes.ts';
import type { RendererCommand, RendererFact, StageHost } from '@dotwork/stage-protocol';
import { initialState } from '../src/app/state.ts';
import { rootReducer } from '../src/app/reducer.ts';
import {
  buildComponentScope,
  selectActiveComponentScope,
  selectActiveVariantCombo,
  selectInspectorSections,
} from '../src/app/selectors.ts';
import {
  enterComponentWorkshop,
  normalizePcRelPath,
  toVariantIdentifier,
} from '../src/app/componentWorkshop.ts';
import { splitPcLayerTree } from '../src/session/pcLayerTree.ts';
import { buildPcControlMutations, buildPcResetMutations } from '../src/session/pcMutations.ts';
import { stageEngine } from '../src/domains/stage/engine.ts';
import { registerInspectorAdapter } from '../src/app/inspector.ts';
import type { PcGraphInterface, PcLayerTree } from '../src/session/types.ts';

function makeBoatPcTree(): PcLayerTree {
  return {
    entry: 'main.pc',
    target: 'dotwork/brushwork',
    nodes: [
      {
        virtId: 'comp:TheBoat',
        sourceId: 'src:TheBoat',
        kind: 'component',
        label: 'TheBoat',
        children: [
          {
            virtId: 'comp:TheBoat/hull',
            sourceId: 'src:hull',
            kind: 'element',
            label: 'hull',
            children: [],
          },
        ],
      },
      {
        virtId: 'scene:0',
        sourceId: 'src:scene0',
        kind: 'scene',
        label: 'Open Sea',
        sceneIndex: 0,
        children: [
          {
            virtId: 'inst:boat',
            sourceId: 'src:boat',
            kind: 'instance',
            label: 'boat',
            componentRef: 'TheBoat',
            componentSourceId: 'src:TheBoat',
            children: [],
          },
        ],
      },
    ],
  };
}

function makeBoatInterface(): PcGraphInterface {
  return {
    entry: 'main.pc',
    target: 'dotwork/brushwork',
    components: [
      {
        name: 'TheBoat',
        isPublic: true,
        file: 'main.pc',
        target: 'dotwork/brushwork',
        props: [],
        variants: [
          { name: 'v180', kind: 'boolean', triggers: [] },
          { name: 'stormy', kind: 'boolean', triggers: [] },
          { name: 'tone', kind: 'exclusive', group: 'tone', states: ['calm', 'dramatic'] },
        ],
      },
    ],
    tokens: [],
    docVariants: [
      {
        name: 'dark',
        qualifiedName: 'dark',
        file: 'main.pc',
        isPublic: true,
        hasTriggers: false,
        overrideCount: 0,
      },
    ],
  };
}

test('Component Workshop scope lifecycle, exclusive/stacked variants, and collision-free Esc unwind', () => {
  const m = createMachine({ initialState, reducer: rootReducer });
  const base = m.getState();
  const pcTree = makeBoatPcTree();
  const pcInterface = makeBoatInterface();

  const seeded = {
    ...base,
    session: { ...base.session, pcTree },
    stage: {
      ...base.stage,
      pcInterface,
      entities: [
        {
          id: 'boat',
          name: 'Boat',
          color: '#ff9900',
          dots: 120,
          indent: 0,
          bodyShape: null,
          at: [0.5, 0.5] as [number, number],
          size: 0.2,
          isBackdrop: false,
        },
      ],
    },
  };

  const built = buildComponentScope(seeded as typeof base, 'TheBoat', { returnEntityId: 'boat' });
  assert.ok(built, 'buildComponentScope should resolve TheBoat');
  assert.equal(built.scope.componentName, 'TheBoat');
  assert.equal(built.scope.componentVirtId, 'comp:TheBoat');
  assert.equal(built.scope.liveInstanceEntityId, 'boat');
  assert.equal(built.scope.usageCount, 1);

  m.dispatch({ type: 'ui/componentScopeEntered', root: built.root, scope: built.scope });
  assert.equal(selectActiveComponentScope(m.getState())?.componentName, 'TheBoat');
  assert.equal(m.getState().selection.entityId, 'comp:TheBoat');
  assert.equal(m.getState().selection.selectedRef, null);

  // Single-click boolean flag focuses that variant; ⌘-click stacks combo; exclusive group replaces within group
  m.dispatch({ type: 'ui/componentVariantToggled', name: 'v180' });
  assert.deepEqual(selectActiveVariantCombo(m.getState()), ['v180']);

  m.dispatch({ type: 'ui/componentVariantToggled', name: 'stormy', stack: true });
  assert.deepEqual(selectActiveVariantCombo(m.getState()), ['v180', 'stormy']);

  m.dispatch({
    type: 'ui/componentVariantToggled',
    name: 'calm',
    exclusiveGroupStates: ['calm', 'dramatic'],
  });
  assert.deepEqual(selectActiveVariantCombo(m.getState()), ['v180', 'stormy', 'calm']);

  m.dispatch({
    type: 'ui/componentVariantToggled',
    name: 'dramatic',
    exclusiveGroupStates: ['calm', 'dramatic'],
  });
  assert.deepEqual(selectActiveVariantCombo(m.getState()), ['v180', 'stormy', 'dramatic']);

  // Reset returns to Base without losing global doc variants
  m.dispatch({ type: 'ui/docVariantToggled', name: 'dark' });
  m.dispatch({ type: 'ui/componentVariantsReset' });
  assert.deepEqual(selectActiveVariantCombo(m.getState()), ['dark']);

  // Enter Isolate mode + select inner child + enable doodle pen -> test exact Esc unwind order
  m.dispatch({ type: 'ui/componentScopeViewModeChanged', viewMode: 'isolated' });
  assert.equal(selectActiveComponentScope(m.getState())?.viewMode, 'isolated');
  assert.equal(m.getState().selection.focusedEntityId, 'boat');

  m.dispatch({ type: 'ui/entitySelected', entityId: 'comp:TheBoat/hull' });
  assert.equal(m.getState().selection.entityId, 'comp:TheBoat/hull');
  assert.equal(m.getState().selection.selectedRef, null);

  m.dispatch({ type: 'ui/doodleModeChanged', mode: 'stroke' });
  assert.equal(m.getState().session.doodleMode, 'stroke');

  // 1st Esc: exits doodle mode ONLY (does not exit isolate or workshop!)
  m.dispatch({ type: 'ui/escapePressed' });
  assert.equal(m.getState().session.doodleMode, 'off');
  assert.equal(selectActiveComponentScope(m.getState())?.viewMode, 'isolated');

  // 2nd Esc: exits Isolate -> In Context (keeps inner child selected)
  m.dispatch({ type: 'ui/escapePressed' });
  assert.equal(selectActiveComponentScope(m.getState())?.viewMode, 'context');
  assert.equal(m.getState().selection.focusedEntityId, null);
  assert.equal(m.getState().selection.entityId, 'comp:TheBoat/hull');

  // 3rd Esc: steps up from inner child to component root
  m.dispatch({ type: 'ui/escapePressed' });
  assert.equal(m.getState().selection.entityId, 'comp:TheBoat');
  assert.equal(selectActiveComponentScope(m.getState())?.componentName, 'TheBoat');

  // 4th Esc: pops Component Workshop and restores `returnEntityId` ('boat')
  m.dispatch({ type: 'ui/escapePressed' });
  assert.equal(selectActiveComponentScope(m.getState()), null);
  assert.equal(m.getState().selection.entityId, 'boat');
});

test('selectInspectorSections suppresses Book-level dials inside Component Workshop', () => {
  registerInspectorAdapter('test/workshop-adapter', {
    engineId: 'test/workshop-adapter',
    inspect: () => [
      {
        id: 'book-look',
        title: 'Look',
        scope: 'scene',
        role: 'dials',
        controls: [{ id: 'style.look', label: 'Look', kind: 'select', value: 'brushed', options: [] }],
      },
    ],
    translateChange: () => null,
  });

  const m = createMachine({ initialState, reducer: rootReducer });
  m.dispatch({
    type: 'ui/appOpened',
    projectId: 'proj-1',
    projects: [
      {
        id: 'proj-1',
        title: 'Boat & Ocean',
        tagline: '',
        engine: 'particle',
        targetId: 'test/workshop-adapter',
        defaultLook: 'brushed',
      } as never,
    ],
  });
  m.dispatch({
    type: 'catalog/bookLoaded',
    book: { name: 'Boat & Ocean', entities: {}, scenes: [] } as never,
    projectId: 'proj-1',
    branchId: 'crafted',
  } as never);
  m.dispatch({ type: 'ui/entitySelected', entityId: 'boat' });

  // Outside Component Workshop: adapter Book-level sections are present
  const outsideSections = selectInspectorSections(m.getState());
  assert.ok(outsideSections.some((s) => s.id === 'book-look'));

  // Inside Component Workshop: Book-level dials must NOT leak into the component inspector
  m.dispatch({
    type: 'ui/componentScopeEntered',
    scope: {
      kind: 'component',
      instanceVirtId: 'comp:TheBoat',
      artifactKey: null,
      targetId: 'test/workshop-adapter',
      label: 'TheBoat',
      sourceFile: 'main.pc',
      readOnly: false,
      usageCount: 1,
      componentName: 'TheBoat',
      componentVirtId: 'comp:TheBoat',
      liveInstanceEntityId: 'boat',
      viewMode: 'context',
      activeVariants: [],
    },
  });
  const insideSections = selectInspectorSections(m.getState());
  assert.equal(
    insideSections.some((s) => s.id === 'book-look'),
    false,
    'Book-level Look dial should not leak inside Component Workshop',
  );
});

test('stageEngine sends target-scoped setVariants and mode-aware setHighlight for HTML & Brushwork workshops', () => {
  const sent: RendererCommand[] = [];
  const fakeHost: StageHost = {
    send(cmd) {
      sent.push(cmd);
    },
    subscribe(_cb: (fact: RendererFact) => void) {
      return () => {};
    },
    dispose() {},
  };

  const m = createMachine({
    initialState,
    reducer: rootReducer,
    engines: [stageEngine],
    deps: {
      getStageHost: () => fakeHost,
    },
  });

  // Enter HTML component workshop (no liveInstanceEntityId -> uses componentVirtId)
  m.dispatch({
    type: 'ui/componentScopeEntered',
    scope: {
      kind: 'component',
      instanceVirtId: 'frame:0',
      artifactKey: null,
      targetId: 'html',
      label: 'HeroCard',
      sourceFile: 'card.pc',
      readOnly: false,
      usageCount: 1,
      componentName: 'HeroCard',
      componentVirtId: 'frame:0',
      liveInstanceEntityId: null,
      viewMode: 'context',
      activeVariants: [],
    },
  });

  assert.ok(
    sent.some(
      (c) =>
        c.kind === 'setHighlight' &&
        c.mode === 'dim' &&
        Array.isArray(c.entityIds) &&
        c.entityIds[0] === 'frame:0',
    ),
    'Entering HTML workshop should dim siblings around componentVirtId',
  );

  // Switch to Isolate mode -> sends setHighlight with mode: 'isolate'
  m.dispatch({ type: 'ui/componentScopeViewModeChanged', viewMode: 'isolated' });
  assert.ok(
    sent.some(
      (c) =>
        c.kind === 'setHighlight' &&
        c.mode === 'isolate' &&
        Array.isArray(c.entityIds) &&
        c.entityIds[0] === 'frame:0',
    ),
    'Switching HTML workshop to Isolate should send mode: isolate',
  );

  // Toggle primary + hovered -> sends targetId-scoped setVariants
  m.dispatch({ type: 'ui/componentVariantToggled', name: 'primary' });
  m.dispatch({ type: 'ui/componentVariantToggled', name: 'hovered', stack: true });
  const lastScoped = [...sent].reverse().find((c) => c.kind === 'setVariants');
  assert.deepEqual(lastScoped, {
    kind: 'setVariants',
    targetId: 'frame:0',
    variants: { primary: true, hovered: true },
  });

  // Exit Workshop -> clears targetId-scoped variants and highlight cleanly
  m.dispatch({ type: 'ui/scopePopped' });
  const afterPopVariants = [...sent].reverse().find((c) => c.kind === 'setVariants');
  assert.deepEqual(afterPopVariants, {
    kind: 'setVariants',
    targetId: 'frame:0',
    variants: {},
  });
  const afterPopHighlight = [...sent].reverse().find((c) => c.kind === 'setHighlight');
  assert.deepEqual(afterPopHighlight, {
    kind: 'setHighlight',
    entityIds: null,
    mode: 'dim',
  });
});

test('ui/scopePushed snapshots callSiteArgs so mount override badges survive entityId=null', () => {
  const m = createMachine({ initialState, reducer: rootReducer });
  m.dispatch({
    type: 'stage/pcInspectedSynced',
    pcInspectedNode: {
      virtId: 'mount-v1',
      sourceId: 'src:mount1',
      kind: 'instance',
      tag: 'Currents',
      name: 'preview',
      args: {
        'flow.lines': { value: 148, origin: { kind: 'instanceArg', argName: 'flow.lines' } },
      },
      styles: {},
    } as never,
  });

  m.dispatch({
    type: 'ui/scopePushed',
    scope: {
      instanceVirtId: 'mount-v1',
      artifactKey: 'currents.pc::Currents',
      targetId: 'dotwork/skin',
      label: 'Currents',
      sourceFile: 'currents.pc',
      readOnly: false,
      usageCount: 1,
    },
  });

  const top = m.getState().selection.scopeStack[0];
  assert.equal(m.getState().selection.entityId, null);
  assert.ok(top?.callSiteArgs && 'flow.lines' in top.callSiteArgs);
});

test('componentWorkshop helpers normalize paths and sanitize Paperclip variant identifiers', () => {
  assert.equal(normalizePcRelPath('/pc/components/boat.pc'), 'components/boat.pc');
  assert.equal(normalizePcRelPath('pc/card.pc'), 'card.pc');
  assert.equal(toVariantIdentifier('Stormy Sea!'), 'stormySea');
  assert.equal(toVariantIdentifier('180'), 'v180');
  assert.equal(toVariantIdentifier('   ', 2), 'variant3');
});

test('buildPcControlMutations & buildPcResetMutations rewrite instance shadow-child style ops to override ops', () => {
  const mockSchema = {
    targetId: 'html',
    ownsControl: (id: string) => id === 'test.color',
    buildSections: () => [],
    buildMutations: (_id: string, value: unknown) => [
      {
        op: 'setElementStyleDecl' as const,
        elementId: 'src-heading',
        property: 'color',
        value: { kind: 'hexColor' as const, value: String(value) },
      },
    ],
    buildResetMutations: () => [
      {
        op: 'removeElementStyleDecl' as const,
        elementId: 'src-heading',
        property: 'color',
      },
    ],
  };

  const shadowHeading = {
    virtId: 'inst-1.src-heading',
    sourceId: 'src-heading',
    sourceFile: 'card.pc',
    kind: 'element' as const,
    tag: 'h2',
    name: 'heading',
    revision: 1,
    ownerInstanceSourceId: 'inst-1',
    args: {},
    styles: {
      color: {
        value: '#ff4488',
        origin: { kind: 'override' as const, path: ['body', 'heading'], overrideId: 'ov-1' },
      },
    },
  };

  const editOps = buildPcControlMutations('test.color', '#00ffaa', {
    elementId: 'src-heading',
    node: shadowHeading,
    styleSchema: mockSchema as never,
  });
  assert.deepEqual(editOps, [
    {
      op: 'setOverrideStyleDecl',
      instanceId: 'inst-1',
      path: ['body', 'heading'],
      property: 'color',
      value: { kind: 'hexColor', value: '#00ffaa' },
    },
  ]);

  const resetOps = buildPcResetMutations('test.color', {
    elementId: 'src-heading',
    node: shadowHeading,
    styleSchema: mockSchema as never,
  });
  assert.deepEqual(resetOps, [
    {
      op: 'removeOverrideStyleDecl',
      instanceId: 'inst-1',
      path: ['body', 'heading'],
      property: 'color',
    },
  ]);
});

test('wrapper components rendering a base component count as usages, badge their target, and enter its Component Workshop', () => {
  const tree: PcLayerTree = {
    entry: 'previews/spacing-variations.pc',
    target: 'html',
    nodes: [
      {
        virtId: 'col-root',
        sourceId: 'comp-density-col',
        sourceFile: 'previews/spacing-variations.pc',
        kind: 'component',
        label: 'DensityColumn',
        tagType: 'div',
        isPublic: false,
        children: [
          {
            virtId: 'stage-bg',
            sourceId: 'stage-bg',
            sourceFile: 'previews/spacing-variations.pc',
            kind: 'element',
            label: 'stageBg',
            tagType: 'div',
            children: [],
          },
        ],
      },
      {
        virtId: 'inst-current',
        sourceId: 'comp-density-01',
        sourceFile: 'previews/spacing-variations.pc',
        kind: 'component',
        label: 'Density01_Current',
        tagType: 'DensityColumn',
        componentRef: 'DensityColumn',
        componentSourceId: 'comp-density-col',
        isPublic: true,
        children: [],
      },
      {
        virtId: 'inst-studio',
        sourceId: 'comp-density-02',
        sourceFile: 'previews/spacing-variations.pc',
        kind: 'component',
        label: 'Density02_StudioBalanced',
        tagType: 'DensityColumn',
        componentRef: 'DensityColumn',
        componentSourceId: 'comp-density-col',
        isPublic: true,
        children: [],
      },
    ],
  };

  const pcInterface: PcGraphInterface = {
    entry: 'previews/spacing-variations.pc',
    target: 'html',
    tokens: [],
    components: [
      {
        name: 'DensityColumn',
        file: 'previews/spacing-variations.pc',
        target: 'html',
        isPublic: false,
        props: [],
        slots: [],
        variants: [{ name: 'density', kind: 'exclusive', group: 'density', states: ['current', 'studio'] }],
      },
      {
        name: 'Density01_Current',
        file: 'previews/spacing-variations.pc',
        target: 'html',
        isPublic: true,
        props: [],
        slots: [],
        variants: [],
      },
    ],
  };

  const split = splitPcLayerTree(tree, pcInterface, {
    entities: [],
    selectedEntityId: null,
    focusedEntityId: null,
    activeSceneIndex: 0,
  });

  const densityColDef = split.components.find((c) => c.name === 'DensityColumn');
  assert.equal(densityColDef?.usageCount, 2);

  const wrapperLayer = split.canvasLayers.find((l) => l.name === 'Density01_Current');
  assert.equal(wrapperLayer?.badge, 'DensityColumn');
  assert.equal(wrapperLayer?.componentRef, 'DensityColumn');
  assert.equal(wrapperLayer?.componentSourceId, 'comp-density-col');

  const dispatched: Array<{ type: string; [k: string]: unknown }> = [];
  const entered = enterComponentWorkshop({
    componentName: 'ns.DensityColumn',
    componentSourceId: 'comp-density-col',
    returnEntityId: 'inst-studio',
    activeVariants: ['studio'],
    activePcPath: 'previews/spacing-variations.pc',
    pcTree: tree,
    pcInterface,
    entityRows: [],
    project: null,
    stageRects: { 'col-root': { x: 2188, y: 0, width: 680, height: 610 } },
    send: (ev) => dispatched.push(ev as { type: string; [k: string]: unknown }),
  });

  assert.equal(entered, true);
  const scopeEv = dispatched.find((e) => e.type === 'ui/componentScopeEntered') as
    | { scope?: { componentName?: string; componentVirtId?: string; usageCount?: number; activeVariants?: string[]; returnEntityId?: string } }
    | undefined;
  assert.equal(scopeEv?.scope?.componentName, 'DensityColumn');
  assert.equal(scopeEv?.scope?.componentVirtId, 'col-root');
  assert.equal(scopeEv?.scope?.usageCount, 2);
  assert.deepEqual(scopeEv?.scope?.activeVariants, ['studio']);
  assert.equal(scopeEv?.scope?.returnEntityId, 'inst-studio');
  assert.ok(dispatched.some((e) => e.type === 'ui/canvasCenterBox'));
});
