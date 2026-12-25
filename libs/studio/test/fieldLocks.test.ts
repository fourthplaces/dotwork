import assert from 'node:assert/strict';
import test from 'node:test';
import {
  applyFieldLockUpdate,
  buildEntityLayerLockPath,
  buildPcLayerLockPath,
  buildPcTokenLockPath,
  isFieldPathPrefixOf,
  normalizeFieldLockPath,
  parseSnapshotFieldLocks,
  resolveCanonicalLayerLockPath,
  resolveFieldLockStatus,
  resolveToggleLockTarget,
} from '../src/domains/session/fieldLocks.ts';
import { createLeftSidebarContext } from '../src/machines/contexts/leftSidebar.gen.ts';
import { leftSidebarPure } from '../src/machines/contexts/leftSidebar.pure.ts';
import { createPcPropertiesContext } from '../src/machines/contexts/pcProperties.gen.ts';
import { pcPropertiesPure } from '../src/machines/contexts/pcProperties.pure.ts';
import { createMachineGroup } from '../src/machines/runtime.ts';
import { buildStudioFocus } from '../src/session/focusAndPatch.ts';
import type { StudioSessionSnapshot } from '../src/session/types.ts';
import { createStudioRuntime } from '../src/studio/studioRuntime.ts';

test('FieldLock path builders match dotwork-server reconciler FieldPath & Paperclip MutationOp segments', () => {
  // Paperclip element / text / component paths
  assert.equal(
    buildPcLayerLockPath({
      filePath: 'pc/screens/recipes.pc',
      sourceId: 'hero-card',
      kind: 'element',
    }),
    'pc/screens/recipes.pc/el/hero-card',
  );
  assert.equal(
    buildPcLayerLockPath({
      filePath: '/screens/./recipes.pc',
      sourceId: 'title-text',
      kind: 'text',
    }),
    'pc/screens/recipes.pc/text/title-text',
  );
  assert.equal(
    buildPcLayerLockPath({
      filePath: 'screens/recipes.pc',
      sourceId: null,
      kind: 'component',
      componentName: 'Workout',
    }),
    'pc/screens/recipes.pc/component/Workout',
  );

  // Paperclip token paths (including dotted namespaces)
  assert.equal(buildPcTokenLockPath('pc/tokens.pc', 'accent'), 'pc/tokens.pc/token/accent');
  assert.equal(
    buildPcTokenLockPath('tokens.pc', 'palette.gold'),
    'pc/tokens.pc/token/palette/gold',
  );

  // Non-Paperclip entity layer lock path
  assert.equal(buildEntityLayerLockPath('design-1', 'sun-hold'), 'design/design-1/layer/sun-hold');

  // Hierarchical prefix matching aligns with reconciler.rs
  assert.equal(
    isFieldPathPrefixOf('pc/tokens.pc/token/palette', 'pc/tokens.pc/token/palette/gold'),
    true,
  );
  assert.equal(
    isFieldPathPrefixOf('pc/screens/recipes.pc/el/hero', 'pc/screens/recipes.pc/el/hero/style/_base/background'),
    true,
  );
  assert.equal(
    isFieldPathPrefixOf('pc/tokens.pc/token/accent', 'pc/tokens.pc/token/accentSoft'),
    false,
  );
  assert.equal(
    normalizeFieldLockPath(['pc', 'screens', 'recipes.pc', 'el', 'hero']),
    'pc/screens/recipes.pc/el/hero',
  );
});

test('parseSnapshotFieldLocks, applyFieldLockUpdate, and resolveFieldLockStatus handle exact and inherited locks', () => {
  const snap = {
    reconciler: {
      locks: [
        { path: ['pc', 'tokens.pc', 'token', 'palette'], owner: 'human:designer' },
        { path: 'pc/screens/recipes.pc/el/hero', owner: 'human:maya' },
      ],
    },
  } as unknown as StudioSessionSnapshot;

  const parsed = parseSnapshotFieldLocks(snap);
  assert.deepEqual(parsed, [
    { path: 'pc/tokens.pc/token/palette', owner: 'human:designer' },
    { path: 'pc/screens/recipes.pc/el/hero', owner: 'human:maya' },
  ]);

  // Exact match
  const exact = resolveFieldLockStatus(parsed, 'pc/screens/recipes.pc/el/hero');
  assert.equal(exact.locked, true);
  assert.equal(exact.exact, true);
  assert.equal(exact.inherited, false);
  assert.equal(exact.owner, 'human:maya');

  // Inherited ancestor lock (locking `palette` protects `palette.gold`)
  const inherited = resolveFieldLockStatus(parsed, 'pc/tokens.pc/token/palette/gold');
  assert.equal(inherited.locked, true);
  assert.equal(inherited.exact, false);
  assert.equal(inherited.inherited, true);
  assert.equal(inherited.owner, 'human:designer');

  // Update add / replace / clear
  const afterAdd = applyFieldLockUpdate(parsed, 'pc/tokens.pc/token/accent', 'human:designer', true);
  assert.equal(resolveFieldLockStatus(afterAdd, 'pc/tokens.pc/token/accent').locked, true);
  const afterClear = applyFieldLockUpdate(afterAdd, 'pc/tokens.pc/token/accent', null, false);
  assert.equal(resolveFieldLockStatus(afterClear, 'pc/tokens.pc/token/accent').locked, false);
});

test('session.machine syncs FieldLocks and surfaces them in buildStudioFocus for AI observability', () => {
  const studio = createStudioRuntime({
    autoStartHostEffects: false,
    seed: {
      projects: [
        {
          id: 'proj-locks',
          title: 'Lock Test',
          collectionTitle: 'Test',
          bookId: null,
          sceneIndex: 0,
          defaultLook: 'brushed',
          pipeline: {},
          targetId: 'html',
          pcPath: 'pc/main.pc',
        },
      ],
      openProjectId: 'proj-locks',
    },
  });

  assert.deepEqual(studio.getState().session.fieldLocks, []);

  studio.contexts.session.in.fieldLockUpdated({
    path: 'pc/main.pc/el/hero',
    owner: 'human:designer',
    locked: true,
  });
  assert.deepEqual(studio.getState().session.fieldLocks, [
    { path: 'pc/main.pc/el/hero', owner: 'human:designer' },
  ]);

  const focus = buildStudioFocus(studio.getState());
  assert.deepEqual(focus.lockedFields, ['pc/main.pc/el/hero']);

  studio.contexts.session.in.fieldLocksSynced({
    locks: [{ path: 'pc/tokens.pc/token/accent', owner: 'human:designer' }],
  });
  assert.deepEqual(studio.getState().session.fieldLocks, [
    { path: 'pc/tokens.pc/token/accent', owner: 'human:designer' },
  ]);

  studio.dispose();
});

test('leftSidebar.machine exposes lockedLayer view state and emits toggleLockLayer on layerLockToggled', () => {
  const group = createMachineGroup();
  const emitted: Array<{ fact: string; payload: Record<string, unknown> }> = [];
  group.bus.subscribe((fact, payload) => emitted.push({ fact, payload }));

  const ctx = createLeftSidebarContext({ pure: leftSidebarPure, group });
  ctx.in.synced({
    width: 280,
    projectTitle: 'Lock Demo',
    focusedEntityName: null,
    entities: [],
    astLayers: [
      {
        id: 'hero-virt',
        sourceId: 'hero-src',
        name: 'HeroCard',
        kind: 'element',
        selected: true,
        toggleable: true,
        deletable: true,
      },
    ],
    componentDefinitions: [],
    activeComponentId: null,
    revealedLayerId: null,
    defaultCollapsedIds: [],
    availableComponents: [],
    activeSceneIndex: null,
    engines: [],
    activeEngineId: null,
    sections: [],
    canvases: [],
    activeCanvasId: null,
    activePcPagePath: 'screens/recipes.pc',
    pcPageCount: 1,
    focusFilesSearchNonce: 0,
    canBackHome: false,
    canQuickFind: true,
    canAddCanvas: false,
    canDuplicateCanvas: false,
    canRemoveCanvas: false,
    canCreateComponent: false,
    canConvertToComponent: false,
    canDetachInstance: false,
    canConvertToSlot: false,
    canUnwrapSlot: false,
    canAddSlot: false,
    canInsertIntoSlot: false,
    canInsertComponent: false,
    canInsertElement: false,
    canMoveLayerNode: false,
    canRenameLayerNode: false,
    canDuplicateLayerNode: false,
    canDeleteLayerNode: false,
    canGoToMainComponent: false,
    canCenterInCanvas: false,
    canSelectSceneIndex: false,
    canPreviewCanvas: false,
    canSelectPcPage: false,
    canLockLayer: true,
    lockedLayerIds: ['hero-src'],
  });

  const row = ctx.views.ui().treeRows.find((r) => r.layerId === 'hero-virt');
  assert.ok(row);
  assert.equal(row.lockable, true);
  assert.equal(row.lockedLayer, true);
  assert.equal(row.toggleLockTestId, 'lock-layer-hero-virt');
  assert.match(row.lockTitle, /Unlock HeroCard/);

  ctx.in.layerLockToggled({ frameId: row.frameId, layerId: 'hero-virt' });
  const last = emitted.at(-1);
  assert.equal(last?.fact, 'leftSidebar/lsCommand');
  assert.equal(last?.payload.emitCmd, 'toggleLockLayer');
  assert.equal(last?.payload.emitA, 'hero-virt');
  assert.equal(last?.payload.emitB, 'hero-src');
  assert.equal(last?.payload.emitC, 'HeroCard');

  ctx.dispose();
});

test('P1-07 + P1-08 + P2-03 + P2-04: unenforceable non-PC entities return null, nested pc/pc/ preserves identity, inherited unlock targets ancestor, and initial snapshot hydrates locks', () => {
  // P1-07: Non-Paperclip entity without pcNode/sourceId MUST return null (never phantom design/<id>/layer/<entity>)
  assert.equal(
    resolveCanonicalLayerLockPath({
      pcNode: null,
      fallbackSourceId: null,
      designId: 'design-1',
      entityId: 'sun-hold',
    }),
    null,
  );

  // P2-04: Nested `pc/pc/card.pc` MUST NOT collide with `pc/card.pc`
  assert.equal(
    normalizeFieldLockPath(['pc', 'pc', 'card.pc', 'el', 'title']),
    'pc/pc/card.pc/el/title',
  );
  assert.equal(
    normalizeFieldLockPath(['pc', 'card.pc', 'el', 'title']),
    'pc/card.pc/el/title',
  );

  // P2-03: Unlocking an inherited child targets the ancestor `matchedPath`
  const locks = [{ path: 'pc/tokens.pc/token/palette', owner: 'human:designer' }];
  const toggle = resolveToggleLockTarget(locks, 'pc/tokens.pc/token/palette/gold');
  assert.deepEqual(toggle, {
    path: 'pc/tokens.pc/token/palette',
    nextLocked: false,
    inherited: true,
  });

  // P1-08: Initial session snapshot hydrates fieldLocks immediately on startHostEffects + canonicalizes code/* updates
  const snap = {
    rev: 2,
    history: [{ id: 'b0', label: 'Original' }],
    reconciler: {
      locks: [{ path: ['pc', 'screens', 'recipes.pc', 'el', 'hero'], owner: 'human:designer' }],
    },
  } as unknown as StudioSessionSnapshot;
  const studio = createStudioRuntime({
    sessionClient: { endpoint: 'http://127.0.0.1:8651/api/dotwork/sessions/s1' } as never,
    initialSessionSnapshot: snap,
  });
  studio.startHostEffects();
  assert.deepEqual(studio.getState().session.fieldLocks, [
    { path: 'pc/screens/recipes.pc/el/hero', owner: 'human:designer' },
  ]);

  // session.pure.ts fieldLockUpdated canonicalizes `code/App.tsx` -> `file/code/App.tsx`
  studio.contexts.session.in.fieldLockUpdated({
    path: 'code/App.tsx',
    owner: 'human:designer',
    locked: true,
  });
  assert.ok(
    studio.getState().session.fieldLocks.some((l) => l.path === 'file/code/App.tsx'),
    'P1-08: session.pure.ts must canonicalize code/* to file/code/*',
  );

  studio.dispose();
});

test('pcProperties.machine emits pcpNodeLockToggled and pcpTokenLockToggled with exact lock paths', () => {
  const group = createMachineGroup();
  const emitted: Array<{ fact: string; payload: Record<string, unknown> }> = [];
  group.bus.subscribe((fact, payload) => emitted.push({ fact, payload }));

  const ctx = createPcPropertiesContext({ pure: pcPropertiesPure, group });
  ctx.in.synced({
    slotKind: 'properties',
    pcData: {
      mode: 'properties',
      nodeId: 'hero-src',
      nodeName: 'HeroCard',
      nodeTag: 'div',
      lockPath: 'pc/screens/recipes.pc/el/hero-src',
      locked: false,
      styles: [],
      attributes: [],
      usedBy: [],
    },
    styleMixin: null,
    pageOverview: null,
    canOverrideSlot: false,
    canResetSlot: false,
    canRenameNode: true,
    canSetModes: false,
    canSetFrameBounds: false,
    canSetTextValue: false,
    canSetStyleDecl: false,
    canRemoveStyleDecl: false,
    canSetPseudoStyleDecl: false,
    canRemovePseudoStyleDecl: false,
    canSetGlobalStyleDecl: false,
    canRemoveGlobalStyleDecl: false,
    canSetAttr: false,
    canRemoveAttr: false,
    canJumpToSource: false,
    canActivateVariant: false,
  });

  assert.equal(ctx.views.ui().canLockNode, true);
  assert.equal(ctx.views.ui().nodeLocked, false);
  ctx.in.nodeLockToggled();
  const nodeEv = emitted.at(-1);
  assert.equal(nodeEv?.fact, 'pcProperties/pcpNodeLockToggled');
  assert.equal(nodeEv?.payload.emitLockPath, 'pc/screens/recipes.pc/el/hero-src');
  assert.equal(nodeEv?.payload.emitLockLabel, 'HeroCard');
  assert.equal(nodeEv?.payload.emitNextLocked, true);

  // Page Overview token swatch lock toggle
  ctx.in.synced({
    slotKind: 'design',
    pcData: null,
    styleMixin: null,
    pageOverview: {
      fileLabel: 'screens/recipes.pc',
      artboards: [],
      swatches: [
        {
          name: 'accent',
          value: '#85aed1',
          lockPath: 'pc/tokens.pc/token/accent',
          locked: true,
        },
      ],
    },
    canOverrideSlot: false,
    canResetSlot: false,
    canRenameNode: false,
    canSetModes: false,
    canSetFrameBounds: false,
    canSetTextValue: false,
    canSetStyleDecl: false,
    canRemoveStyleDecl: false,
    canSetPseudoStyleDecl: false,
    canRemovePseudoStyleDecl: false,
    canSetGlobalStyleDecl: false,
    canRemoveGlobalStyleDecl: false,
    canSetAttr: false,
    canRemoveAttr: false,
    canJumpToSource: false,
    canActivateVariant: false,
  });

  const sw = ctx.views.ui().swatchRows[0];
  assert.ok(sw);
  assert.equal(sw.locked, true);
  assert.equal(sw.lockable, true);
  assert.equal(sw.testId, 'pc-token-swatch-accent');
  ctx.in.swatchLockClicked({ lockPath: sw.lockPath, name: sw.name, locked: sw.locked });
  const tokEv = emitted.at(-1);
  assert.equal(tokEv?.fact, 'pcProperties/pcpTokenLockToggled');
  assert.equal(tokEv?.payload.emitLockPath, 'pc/tokens.pc/token/accent');
  assert.equal(tokEv?.payload.emitLockLabel, 'accent');
  assert.equal(tokEv?.payload.emitNextLocked, false);

  ctx.dispose();
});

test('P1-07 + P1-08 + P2-03 + P2-04: unenforceable non-PC entities return null, nested pc/pc/ preserves identity, inherited unlock targets ancestor, and initial snapshot hydrates locks', () => {
  // P1-07: Non-Paperclip entity without pcNode/sourceId MUST return null (never phantom design/<id>/layer/<entity>)
  assert.equal(
    resolveCanonicalLayerLockPath({
      pcNode: null,
      fallbackSourceId: null,
      designId: 'design-1',
      entityId: 'sun-hold',
    }),
    null,
  );

  // P2-04: Nested `pc/pc/card.pc` MUST NOT collide with `pc/card.pc`
  assert.equal(
    normalizeFieldLockPath(['pc', 'pc', 'card.pc', 'el', 'title']),
    'pc/pc/card.pc/el/title',
  );
  assert.equal(
    normalizeFieldLockPath(['pc', 'card.pc', 'el', 'title']),
    'pc/card.pc/el/title',
  );

  // P2-03: Unlocking an inherited child targets the ancestor `matchedPath`
  const locks = [{ path: 'pc/tokens.pc/token/palette', owner: 'human:designer' }];
  const toggle = resolveToggleLockTarget(locks, 'pc/tokens.pc/token/palette/gold');
  assert.deepEqual(toggle, {
    path: 'pc/tokens.pc/token/palette',
    nextLocked: false,
    inherited: true,
  });

  // P1-08: Initial session snapshot hydrates fieldLocks immediately on startHostEffects + canonicalizes code/* updates
  const snap = {
    rev: 2,
    history: [{ id: 'b0', label: 'Original' }],
    reconciler: {
      locks: [{ path: ['pc', 'screens', 'recipes.pc', 'el', 'hero'], owner: 'human:designer' }],
    },
  } as unknown as StudioSessionSnapshot;
  const studio = createStudioRuntime({
    sessionClient: { endpoint: 'http://127.0.0.1:8651/api/dotwork/sessions/s1' } as never,
    initialSessionSnapshot: snap,
  });
  studio.startHostEffects();
  assert.deepEqual(studio.getState().session.fieldLocks, [
    { path: 'pc/screens/recipes.pc/el/hero', owner: 'human:designer' },
  ]);

  // session.pure.ts fieldLockUpdated canonicalizes `code/App.tsx` -> `file/code/App.tsx`
  studio.contexts.session.in.fieldLockUpdated({
    path: 'code/App.tsx',
    owner: 'human:designer',
    locked: true,
  });
  assert.ok(
    studio.getState().session.fieldLocks.some((l) => l.path === 'file/code/App.tsx'),
    'P1-08: session.pure.ts must canonicalize code/* to file/code/*',
  );

  studio.dispose();
});
