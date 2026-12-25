import assert from 'node:assert/strict';
import test from 'node:test';
import type { RendererCommand, StageHost } from '@dotwork/stage-protocol';
import {
  bindStudioKeymap,
  createStudioCommandRegistry,
} from '../src/commands/registry.ts';
import { buildStageSessionSyncEvent } from '../src/domains/stage/sessionSyncHelper.ts';
import { createCanvasCompareContext } from '../src/machines/contexts/canvasCompare.gen.ts';
import { canvasComparePure } from '../src/machines/contexts/canvasCompare.pure.ts';
import { createMachineGroup } from '../src/machines/runtime.ts';
import { createCanvasCompareController } from '../src/session/canvasCompareController.ts';
import type { DotworkSessionClient } from '../src/session/client.ts';
import { createCompiledPayloadHydrator } from '../src/session/compiledPayload.ts';
import { createStudioRuntime } from '../src/studio/studioRuntime.ts';

function createMockHost(): { host: StageHost; commands: RendererCommand[] } {
  const commands: RendererCommand[] = [];
  const host = {
    send(cmd: RendererCommand) {
      commands.push(cmd);
    },
    dispose() {},
  } as unknown as StageHost;
  return { host, commands };
}

test('canvasCompare.machine enforces properties, hold vs toggle semantics, and entered/exited facts', () => {
  const group = createMachineGroup();
  const facts: string[] = [];
  group.bus.subscribe((fact) => facts.push(fact));

  const ctx = createCanvasCompareContext({
    pure: canvasComparePure,
    group,
    enforceProperties: true,
  });

  // Initial state: idle, cannot compare -> holdStarted / toggleClicked are ignored
  assert.equal(ctx.getSnapshot().flow.state, 'idle');
  assert.equal(ctx.views.ui().canCompare, false);
  ctx.in.holdStarted();
  ctx.in.toggleClicked();
  assert.equal(ctx.getSnapshot().flow.state, 'idle');
  assert.equal(facts.length, 0);

  // Sync availability -> holdStarted enters active & emits ccCompareEntered
  ctx.in.availabilitySynced({ canCompare: true, beforeLabel: 'Before Hero spacing' });
  assert.equal(ctx.views.ui().canCompare, true);
  ctx.in.holdStarted();
  assert.equal(ctx.getSnapshot().flow.state, 'active');
  assert.equal(ctx.views.ui().comparing, true);
  assert.equal(ctx.views.ui().loading, true);
  assert.equal(ctx.views.ui().triggerKind, 'hold');
  assert.equal(facts.at(-1), 'canvasCompare/ccCompareEntered');

  // compareLoaded clears loading and updates label
  ctx.in.compareLoaded({ beforeLabel: 'Beat 4 · Hero Card' });
  assert.equal(ctx.views.ui().loading, false);
  assert.equal(ctx.views.ui().bannerText, 'Beat 4 · Hero Card');

  // holdEnded exits hold mode & emits ccCompareExited
  ctx.in.holdEnded();
  assert.equal(ctx.getSnapshot().flow.state, 'idle');
  assert.equal(ctx.views.ui().comparing, false);
  assert.equal(ctx.views.ui().loading, false);
  assert.equal(facts.at(-1), 'canvasCompare/ccCompareExited');

  // Toggle mode: holdEnded MUST NOT exit toggle mode!
  ctx.in.toggleClicked();
  assert.equal(ctx.getSnapshot().flow.state, 'active');
  assert.equal(ctx.views.ui().triggerKind, 'toggle');
  ctx.in.compareLoaded({ beforeLabel: 'Previous edit' });
  const factCountBeforeHoldEnd = facts.length;
  ctx.in.holdEnded();
  assert.equal(ctx.getSnapshot().flow.state, 'active');
  assert.equal(facts.length, factCountBeforeHoldEnd);

  // availabilitySynced(canCompare: false) auto-exits active cleanly
  ctx.in.availabilitySynced({ canCompare: false, beforeLabel: 'Previous edit' });
  assert.equal(ctx.getSnapshot().flow.state, 'idle');
  assert.equal(ctx.views.ui().canCompare, false);
  assert.equal(facts.at(-1), 'canvasCompare/ccCompareExited');

  // compareFailed transitions back to idle and records lastError
  ctx.in.availabilitySynced({ canCompare: true, beforeLabel: 'Previous edit' });
  ctx.in.toggleClicked();
  assert.equal(ctx.getSnapshot().flow.state, 'active');
  ctx.in.compareFailed({ error: 'Beat missing' });
  assert.equal(ctx.getSnapshot().flow.state, 'idle');
  assert.equal(ctx.getSnapshot().flowData.lastError, 'Beat missing');
  assert.equal(facts.at(-1), 'canvasCompare/ccCompareExited');

  // dismissed exits active cleanly
  ctx.in.toggleClicked();
  assert.equal(ctx.getSnapshot().flow.state, 'active');
  ctx.in.dismissed();
  assert.equal(ctx.getSnapshot().flow.state, 'idle');
  assert.equal(facts.at(-1), 'canvasCompare/ccCompareExited');

  ctx.dispose();
  group.dispose();
});

test('payloadHydrator tracks (before, current) compare pairs and notifies subscribers', () => {
  const studio = createStudioRuntime({
    autoStartHostEffects: false,
    seed: {
      projects: [
        {
          id: 'proj-cmp',
          title: 'Compare App',
          collectionTitle: 'Test',
          bookId: null,
          sceneIndex: 0,
          defaultLook: 'brushed',
          pipeline: {},
          targetId: 'html',
          surfaceKind: 'dom',
          pcPath: 'pc/main.pc',
        },
      ],
      openProjectId: 'proj-cmp',
    },
  });
  const hydrator = createCompiledPayloadHydrator();
  const { host } = createMockHost();
  let notifications = 0;
  const unsub = hydrator.subscribeCompare(() => {
    notifications += 1;
  });

  const v1 = { payload: { version: 1, css: '.a{color:red}' } };
  const v2 = { payload: { version: 2, css: '.a{color:blue}' } };
  const v3 = { payload: { version: 3, css: '.a{color:green}' } };

  // After 1st hydrate: current exists, no before pair yet
  hydrator.apply({
    compiled: v1,
    pcPath: 'pc/main.pc',
    projectId: 'proj-cmp',
    host,
    state: studio.getState(),
    studio,
  });
  assert.equal(hydrator.getComparePair('pc/main.pc'), null);
  assert.equal(hydrator.getCurrent('main.pc'), v1);
  assert.equal(notifications, 1);

  // After 2nd hydrate: pair is (v1, v2)
  hydrator.apply({
    compiled: v2,
    pcPath: 'pc/main.pc',
    projectId: 'proj-cmp',
    host,
    state: studio.getState(),
    studio,
  });
  assert.deepEqual(hydrator.getComparePair('main.pc'), { before: v1, current: v2 });
  assert.equal(notifications, 2);

  // After 3rd hydrate: pair advances to (v2, v3)
  hydrator.apply({
    compiled: v3,
    pcPath: 'pc/main.pc',
    projectId: 'proj-cmp',
    host,
    state: studio.getState(),
    studio,
  });
  assert.deepEqual(hydrator.getComparePair('pc/main.pc'), { before: v2, current: v3 });

  // clearCompare clears cleanly
  hydrator.clearCompare('pc/main.pc');
  assert.equal(hydrator.getComparePair('pc/main.pc'), null);

  unsub();
  studio.dispose();
});

test('createCanvasCompareController swaps 0ms in-memory payloads and auto-dismisses on preview or page switch', () => {
  const studio = createStudioRuntime({
    autoStartHostEffects: false,
    seed: {
      projects: [
        {
          id: 'proj-html',
          title: 'HTML App',
          collectionTitle: 'Test',
          bookId: null,
          sceneIndex: 0,
          defaultLook: 'brushed',
          pipeline: {},
          targetId: 'html',
          surfaceKind: 'dom',
          pcPath: 'pc/home.pc',
        },
      ],
      openProjectId: 'proj-html',
    },
  });
  const hydrator = createCompiledPayloadHydrator();
  const { host, commands } = createMockHost();
  let activePath: string | null = 'pc/home.pc';

  const compare = createCanvasCompareController({
    studio,
    payloadHydrator: hydrator,
    getSessionClient: () => null,
    getHost: () => host,
    getActivePcPath: () => activePath,
    isHistoryReelActive: () => false,
  });

  // Initially cannot compare
  assert.equal(compare.getSnapshot().canCompare, false);
  assert.equal(compare.startHold(), false);

  const v1 = { payload: { html: '<div id="v1"/>' } };
  const v2 = { payload: { html: '<div id="v2"/>' } };
  hydrator.apply({
    compiled: v1,
    pcPath: 'pc/home.pc',
    projectId: 'proj-html',
    host,
    state: studio.getState(),
    studio,
  });
  hydrator.apply({
    compiled: v2,
    pcPath: 'pc/home.pc',
    projectId: 'proj-html',
    host,
    state: studio.getState(),
    studio,
  });

  compare.syncAvailability();
  assert.equal(compare.getSnapshot().canCompare, true);
  commands.length = 0;

  // Hold compare -> immediately sends v1 (before)
  assert.equal(compare.startHold(), true);
  assert.equal(compare.isComparing(), true);
  assert.equal(compare.getSnapshot().loading, false);
  assert.equal(commands.length, 1);
  assert.equal(commands[0]?.kind, 'applyPayload');
  assert.equal((commands[0] as { payload: { html: string } }).payload.html, '<div id="v1"/>');

  // Release hold -> immediately restores v2 (current)
  compare.endHold();
  assert.equal(compare.isComparing(), false);
  assert.equal(commands.length, 2);
  assert.equal((commands[1] as { payload: { html: string } }).payload.html, '<div id="v2"/>');

  // Toggle on, then switch to another page -> dismisses WITHOUT overwriting new page with v2!
  assert.equal(compare.toggle(), true);
  assert.equal(compare.isComparing(), true);
  commands.length = 0;
  activePath = 'pc/about.pc';
  compare.syncAvailability();
  assert.equal(compare.isComparing(), false);
  assert.equal(commands.length, 0);

  // Switch back to home.pc, toggle on, enter previewMode -> auto-dismisses & restores live
  activePath = 'pc/home.pc';
  compare.syncAvailability();
  assert.equal(compare.toggle(), true);
  commands.length = 0;
  studio.actions.togglePreview(true);
  compare.syncAvailability();
  assert.equal(compare.isComparing(), false);
  assert.equal(commands.length, 1);
  assert.equal((commands[0] as { payload: { html: string } }).payload.html, '<div id="v2"/>');

  compare.dispose();
  studio.dispose();
});

test('createCanvasCompareController server DAG fallback compiles parent beat once and caches for 0ms repeat holds', async () => {
  const studio = createStudioRuntime({
    autoStartHostEffects: false,
    seed: {
      projects: [
        {
          id: 'proj-dag',
          title: 'DAG App',
          collectionTitle: 'Test',
          bookId: null,
          sceneIndex: 0,
          defaultLook: 'brushed',
          pipeline: {},
          targetId: 'html',
          surfaceKind: 'dom',
          pcPath: 'pc/main.pc',
        },
      ],
      openProjectId: 'proj-dag',
    },
  });
  // Seed sessionHistory with 2 beats (rawHistory[0] is Original, rawHistory[1] is first edit)
  studio.contexts.stage.in.sessionSynced(
    buildStageSessionSyncEvent(
      {
        rev: 2,
        history: [
          { id: 'b0', label: 'Original', by: 'user' },
          { id: 'b1', label: 'Initial hero', by: 'user' },
          { id: 'b2', label: 'Refine CTA', by: 'ai' },
        ],
        historyCursor: 2,
      } as unknown as Parameters<typeof buildStageSessionSyncEvent>[0],
      'http://127.0.0.1:4179',
    ),
  );

  const hydrator = createCompiledPayloadHydrator();
  const { host, commands } = createMockHost();
  const livePayload = { payload: { html: '<main>v2-live</main>' } };
  hydrator.apply({
    compiled: livePayload,
    pcPath: 'pc/main.pc',
    projectId: 'proj-dag',
    host,
    state: studio.getState(),
    studio,
  });
  commands.length = 0;

  let compileBeatCalls = 0;
  const mockClient = {
    async getHistoryBeats() {
      return {
        liveBeatId: 'b2',
        refs: { main: 'b2' },
        beats: [
          { id: 'b1', label: 'Initial hero', parentId: null, author: 'human' },
          { id: 'b2', label: 'Refine CTA', parentId: 'b1', author: 'ai' },
        ],
      };
    },
    async compileHistoryBeat(beatId: string) {
      compileBeatCalls += 1;
      return { payload: { html: `<main>${beatId}-before</main>` } };
    },
  } as unknown as DotworkSessionClient;

  const compare = createCanvasCompareController({
    studio,
    payloadHydrator: hydrator,
    getSessionClient: () => mockClient,
    getHost: () => host,
    getActivePcPath: () => 'pc/main.pc',
    isHistoryReelActive: () => false,
  });

  assert.equal(compare.getSnapshot().canCompare, true);
  assert.equal(compare.toggle(), true);
  await new Promise((r) => setTimeout(r, 10));

  assert.equal(compileBeatCalls, 1);
  assert.equal(compare.getSnapshot().loading, false);
  assert.equal(compare.getSnapshot().bannerText, 'Initial hero');
  assert.equal((commands.at(-1) as { payload: { html: string } }).payload.html, '<main>b1-before</main>');

  // Exit -> restores live payload synchronously from hydrator.getCurrent
  compare.dismiss();
  assert.equal((commands.at(-1) as { payload: { html: string } }).payload.html, '<main>v2-live</main>');

  // Second compare uses cached server beat (0 additional compileHistoryBeat calls!)
  assert.equal(compare.toggle(), true);
  await new Promise((r) => setTimeout(r, 10));
  assert.equal(compileBeatCalls, 1);

  compare.dispose();
  studio.dispose();
});

test('view.compare_before (Hold \\) fires startCompareBefore on Backslash keydown and endCompareBefore on keyup / blur', () => {
  const studio = createStudioRuntime({
    autoStartHostEffects: false,
    seed: {
      projects: [
        {
          id: 'proj-key',
          title: 'Keymap App',
          collectionTitle: 'Test',
          bookId: null,
          sceneIndex: 0,
          defaultLook: 'brushed',
          pipeline: {},
          targetId: 'html',
          surfaceKind: 'dom',
          pcPath: 'pc/main.pc',
        },
      ],
      openProjectId: 'proj-key',
    },
  });

  const registry = createStudioCommandRegistry();
  const cmd = registry.get('view.compare_before');
  assert.ok(cmd, 'view.compare_before must be registered');
  assert.equal(cmd.shortcut, '\\');
  assert.equal(cmd.hold, true);

  let starts = 0;
  let ends = 0;
  const listeners = new Map<string, Array<(e: unknown) => void>>();
  const fakeTarget = {
    addEventListener(type: string, fn: (e: unknown) => void) {
      const list = listeners.get(type) ?? [];
      list.push(fn);
      listeners.set(type, list);
    },
    removeEventListener(type: string, fn: (e: unknown) => void) {
      const list = listeners.get(type) ?? [];
      listeners.set(
        type,
        list.filter((f) => f !== fn),
      );
    },
  } as unknown as Window;

  const unbind = bindStudioKeymap(
    registry,
    () => ({
      state: studio.getState(),
      studio,
      startCompareBefore: () => {
        starts += 1;
        return true;
      },
      endCompareBefore: () => {
        ends += 1;
      },
    }),
    fakeTarget,
  );

  let prevented = 0;
  const dispatch = (type: 'keydown' | 'keyup', ev: Record<string, unknown>) => {
    for (const fn of listeners.get(type) ?? []) {
      fn({
        ...ev,
        preventDefault() {
          prevented += 1;
        },
      });
    }
  };

  dispatch('keydown', { key: '\\', code: 'Backslash', repeat: false });
  assert.equal(starts, 1);
  assert.equal(ends, 0);
  assert.equal(prevented, 1);

  // Auto-repeat keydown while held is consumed without re-entering
  dispatch('keydown', { key: '\\', code: 'Backslash', repeat: true });
  assert.equal(starts, 1);
  assert.equal(prevented, 2);

  // Keyup releases hold cleanly
  dispatch('keyup', { key: '\\', code: 'Backslash' });
  assert.equal(ends, 1);

  unbind();
  studio.dispose();
});
