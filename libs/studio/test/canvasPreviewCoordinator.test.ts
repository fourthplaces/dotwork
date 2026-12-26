// Shared-host cross-controller integration tests for `CanvasPreviewCoordinator`
// covering Compare, Variations, Export, and CommandRegistry modal guards on one StageHost.

import assert from 'node:assert/strict';
import test from 'node:test';
import {
  RenderEngineRegistry,
  type RendererCommand,
  type StageHost,
} from '@dotwork/stage-protocol';
import {
  bindStudioKeymap,
  createStudioCommandRegistry,
} from '../src/commands/registry.ts';
import { buildStageSessionSyncEvent } from '../src/domains/stage/sessionSyncHelper.ts';
import { createCanvasCompareController } from '../src/session/canvasCompareController.ts';
import { createCanvasPreviewLease } from '../src/session/canvasPreviewLease.ts';
import { DotworkSessionClient } from '../src/session/client.ts';
import { createCodeExportDrawerController } from '../src/session/codeExportDrawerController.ts';
import { createCompiledPayloadHydrator } from '../src/session/compiledPayload.ts';
import { createHistoryReelController } from '../src/session/historyReelController.ts';
import { createVariationsGalleryController } from '../src/session/variationsGalleryController.ts';
import { createStudioRuntime } from '../src/studio/studioRuntime.ts';

function makeProject(id = 'p-shared') {
  return {
    id,
    title: 'Shared Host Project',
    collectionTitle: 'Test',
    bookId: null,
    sceneIndex: 0,
    engine: 'html' as const,
    targetId: 'html',
    engineBadge: 'HTML',
    pcPath: 'screen.pc',
    defaultLook: 'brushed',
    pipeline: {},
  };
}

function createRecordingHost(): {
  host: StageHost;
  commands: RendererCommand[];
  currentVersion: () => string;
} {
  const commands: RendererCommand[] = [];
  let version = 'none';
  const host = {
    send(cmd: RendererCommand) {
      commands.push(cmd);
      if (cmd.kind === 'applyPayload' && cmd.payload && typeof cmd.payload === 'object') {
        const v = (cmd.payload as { version?: string }).version;
        if (typeof v === 'string') version = v;
      }
    },
    dispose() {},
  } as unknown as StageHost;
  return { host, commands, currentVersion: () => version };
}

test('R2-P1-01 + R2-P1-04 + R2-P1-06: Compare, Variations, and Export coordinate cleanly on one shared CanvasPreviewCoordinator', async () => {
  const studio = createStudioRuntime();
  studio.actions.appOpened({ projectId: 'p-shared', projects: [makeProject('p-shared')] });
  const { host, currentVersion } = createRecordingHost();
  const payloadHydrator = createCompiledPayloadHydrator();
  const engineRegistry = new RenderEngineRegistry();

  let liveServerVersion = 'V2';
  let holdLiveCompile: ((val: { payload: { version: string } }) => void) | null = null;
  let delayLiveCompile = false;
  let compileBeatPathSeen: string | null | undefined = undefined;

  const mockClient = {
    async describeExplorations() {
      return { engines: [{ targetId: 'html', availability: 'available' }] };
    },
    async startExploration() {
      return { explorationId: 'exp-1', runId: 'run-1', generation: 1 };
    },
    async getExploration() {
      return {
        explorationId: 'exp-1',
        runs: [
          {
            runId: 'run-1',
            generation: 1,
            slots: [
              { slot: 0, status: 'ready', candidateId: 'cand-a' },
              { slot: 1, status: 'ready', candidateId: 'cand-b' },
            ],
          },
        ],
        candidates: {
          'cand-a': [
            {
              id: 'cand-a',
              revision: 1,
              slot: 0,
              targetId: 'html',
              label: 'Direction A',
              draftTakeRef: 'explore/exp-1/cand-a-r1',
              activePcPath: 'screen.pc',
              artifacts: [],
              checkpoints: [],
            },
          ],
          'cand-b': [
            {
              id: 'cand-b',
              revision: 1,
              slot: 1,
              targetId: 'html',
              label: 'Direction B',
              draftTakeRef: 'explore/exp-1/cand-b-r1',
              activePcPath: 'screen.pc',
              artifacts: [],
              checkpoints: [],
            },
          ],
        },
        favorites: [],
      };
    },
    async compileHistoryBeat(beatId: string, path?: string | null) {
      compileBeatPathSeen = path;
      return {
        beatId,
        path: path ?? 'screen.pc',
        targetId: 'html',
        payload: { version: beatId.includes('cand-a') ? 'Cand-A' : 'Cand-B' },
      };
    },
    async compilePcFile() {
      if (delayLiveCompile) {
        return await new Promise<{ payload: { version: string } }>((resolve) => {
          holdLiveCompile = resolve;
        });
      }
      return { payload: { version: liveServerVersion } };
    },
    async promoteExplorationCandidate() {
      // Simulate server emitting `pc_updated` BEFORE returning HTTP receipt (shielded by lease!)
      liveServerVersion = 'Committed-B';
      payloadHydrator.markLivePatched('screen.pc');
      previewLease.markLiveDirty();
      return { ok: true };
    },
    async getSnapshot() {
      return {};
    },
    async cancelExploration() {},
    explorationArtifactUrl: (d: string) => `/art/${d}`,
  } as unknown as DotworkSessionClient;

  const previewLease = createCanvasPreviewLease({
    studio,
    payloadHydrator,
    engineRegistry,
    getSessionClient: () => mockClient,
    getHost: () => host,
    getActivePcPath: () => 'screen.pc',
  });

  // Hydrate V1 -> V2 so Compare has a clean 0ms pair
  payloadHydrator.apply({
    compiled: { payload: { version: 'V1' } },
    pcPath: 'screen.pc',
    projectId: 'p-shared',
    host,
    state: studio.getState(),
    studio,
  });
  payloadHydrator.apply({
    compiled: { payload: { version: 'V2' } },
    pcPath: 'screen.pc',
    projectId: 'p-shared',
    host,
    state: studio.getState(),
    studio,
  });
  assert.equal(currentVersion(), 'V2');

  const compare = createCanvasCompareController({
    studio,
    payloadHydrator,
    previewLease,
    engineRegistry,
    getSessionClient: () => mockClient,
    getHost: () => host,
    getActivePcPath: () => 'screen.pc',
    isHistoryReelActive: () => false,
  });

  const gallery = createVariationsGalleryController({
    studio,
    payloadHydrator,
    previewLease,
    engineRegistry,
    getSessionClient: () => mockClient,
    getHost: () => host,
    getActivePcPath: () => 'screen.pc',
    onRecordRecentEdit: () => {},
    onPreviewVariation: async () => {},
    onKeepVariation: async () => {},
    onDismissVariations: async () => {},
  });

  let capturedVersionAtExport = 'unset';
  const drawer = createCodeExportDrawerController({
    studio,
    engineRegistry,
    getSessionClient: () => mockClient,
    getHost: () => host,
    getActivePcPath: () => 'screen.pc',
    exportDotwork: async () => null,
    ensureLiveCanvas: () => previewLease.ensureLive(),
    capturePreviewPngAsync: async () => {
      capturedVersionAtExport = currentVersion();
      return 'data:image/png;base64,iVBORw0KGgo=';
    },
  });

  // 1. R2-P1-01 (Preemption): Toggle Compare (V1) -> open Variations & preview Cand-A -> release Compare
  //    Compare MUST NOT paint V2 over Cand-A because Variations preempted its lease!
  assert.equal(compare.toggle(), true);
  assert.equal(currentVersion(), 'V1');
  assert.equal(gallery.open(), true);
  await new Promise((r) => setTimeout(r, 20));
  gallery.ctx.in.tilePreviewClicked({ id: 'cand-a@1' });
  await new Promise((r) => setTimeout(r, 15));
  assert.equal(compileBeatPathSeen, 'screen.pc', 'R2-P1-07: candidate activePcPath passed explicitly');
  assert.equal(currentVersion(), 'Cand-A');
  assert.equal(compare.isComparing(), false, 'R2-P1-01: preempted Compare dismissed its state');
  compare.dismiss();
  assert.equal(currentVersion(), 'Cand-A', 'R2-P1-01: preempted Compare MUST NOT overwrite Variations');

  // 2. R2-P1-04a (Preview A, Keep B while server emits pc_updated before receipt):
  //    Canvas MUST land on Committed-B, NOT stay stuck on Cand-A!
  gallery.ctx.in.tileKeepClicked({ id: 'cand-b@1' });
  await new Promise((r) => setTimeout(r, 25));
  assert.equal(gallery.isOpen(), false);
  assert.equal(
    currentVersion(),
    'Committed-B',
    'R2-P1-04: Keep B while previewing A MUST restore Committed-B on canvas',
  );

  // 3. R2-P1-04b (Dismiss All after live edit): single restore MUST NOT self-cancel!
  assert.equal(gallery.open({ autoRoll: false }), true);
  await new Promise((r) => setTimeout(r, 20));
  gallery.ctx.in.tilePreviewClicked({ id: 'cand-a@1' });
  await new Promise((r) => setTimeout(r, 15));
  assert.equal(currentVersion(), 'Cand-A');
  liveServerVersion = 'Live-After-Dismiss';
  payloadHydrator.markLivePatched('screen.pc');
  previewLease.markLiveDirty();
  gallery.ctx.in.dismissAllClicked();
  await new Promise((r) => setTimeout(r, 20));
  assert.equal(
    currentVersion(),
    'Live-After-Dismiss',
    'R2-P1-04: Dismiss All MUST restore authoritative live state (no double-restore cancellation)',
  );

  // 4. R2-P1-06 (Export awaits async live restore):
  //    Re-hydrate V1 -> V2, enter Compare (V1), mark live dirty (V3 delayed), open Export on PNG ->
  //    capturePreviewPngAsync MUST wait for V3 before reading host!
  payloadHydrator.apply({
    compiled: { payload: { version: 'V1' } },
    pcPath: 'screen.pc',
    projectId: 'p-shared',
    host,
    state: studio.getState(),
    studio,
  });
  payloadHydrator.apply({
    compiled: { payload: { version: 'V2' } },
    pcPath: 'screen.pc',
    projectId: 'p-shared',
    host,
    state: studio.getState(),
    studio,
  });
  assert.equal(compare.toggle(), true);
  assert.equal(currentVersion(), 'V1');
  delayLiveCompile = true;
  payloadHydrator.markLivePatched('screen.pc');
  previewLease.markLiveDirty();

  assert.equal(drawer.open('frame:png'), true);
  await new Promise((r) => setTimeout(r, 10));
  assert.equal(
    capturedVersionAtExport,
    'unset',
    'R2-P1-06: PNG capture MUST wait until async live restore finishes',
  );
  (holdLiveCompile as ((val: { payload: { version: string } }) => void) | null)?.({
    payload: { version: 'V3-Restored' },
  });
  await new Promise((r) => setTimeout(r, 15));
  assert.equal(capturedVersionAtExport, 'V3-Restored', 'R2-P1-06: PNG export read restored live V3');

  drawer.dispose();
  gallery.dispose();
  compare.dispose();
  studio.dispose();
});

test('R2-P1-03 + R2-P1-09: early Compare release during pending getHistoryBeats drains liveDirty, and open modal blocks Backspace delete', async () => {
  const studio = createStudioRuntime();
  studio.actions.appOpened({ projectId: 'p-early', projects: [makeProject('p-early')] });
  studio.contexts.stage.in.sessionSynced(
    buildStageSessionSyncEvent(
      {
        rev: 2,
        history: [
          { id: 'b0', label: 'Original' },
          { id: 'b1', label: 'Edit 1' },
        ],
      } as never,
      'http://127.0.0.1:8651/api/dotwork/sessions/s1',
    ),
  );

  const { host, currentVersion } = createRecordingHost();
  const payloadHydrator = createCompiledPayloadHydrator();
  let resolveBeats!: (val: unknown) => void;
  let liveRecompiles = 0;

  const mockClient = {
    async getHistoryBeats() {
      return await new Promise((resolve) => {
        resolveBeats = resolve;
      });
    },
    async compilePcFile() {
      liveRecompiles += 1;
      return { payload: { version: 'Live-Drained' } };
    },
  } as unknown as DotworkSessionClient;

  const previewLease = createCanvasPreviewLease({
    studio,
    payloadHydrator,
    getSessionClient: () => mockClient,
    getHost: () => host,
    getActivePcPath: () => 'screen.pc',
  });
  const compare = createCanvasCompareController({
    studio,
    payloadHydrator,
    previewLease,
    getSessionClient: () => mockClient,
    getHost: () => host,
    getActivePcPath: () => 'screen.pc',
    isHistoryReelActive: () => false,
  });

  // Start server Compare (getHistoryBeats pending), receive live update, release BEFORE beats resolve
  assert.equal(compare.startHold(), true);
  payloadHydrator.markLivePatched('screen.pc');
  previewLease.markLiveDirty();
  compare.endHold();
  await new Promise((r) => setTimeout(r, 15));
  assert.equal(liveRecompiles, 1, 'R2-P1-03: early release MUST drain liveDirty via live recompile');
  assert.equal(currentVersion(), 'Live-Drained');
  resolveBeats({ liveBeatId: 'b1', beats: [] });

  // R2-P1-09: Backspace MUST NOT fire edit.delete_selected while Variations or Export modal is open
  studio.actions.selectEntity('node-1', { mode: 'replace' });
  const registry = createStudioCommandRegistry();
  let deleted = 0;
  const listeners = new Map<string, Array<(ev: unknown) => void>>();
  const fakeTarget = {
    addEventListener(type: string, fn: (ev: unknown) => void) {
      const list = listeners.get(type) ?? [];
      list.push(fn);
      listeners.set(type, list);
    },
    removeEventListener() {},
  } as unknown as Window;

  const unbind = bindStudioKeymap(
    registry,
    () => ({
      state: studio.getState(),
      studio,
      deleteSelectedPcNode: () => {
        deleted += 1;
        return true;
      },
      isModalOverlayOpen: () => true,
    }),
    fakeTarget,
  );
  for (const fn of listeners.get('keydown') ?? []) {
    fn({ key: 'Backspace', code: 'Backspace', preventDefault() {} });
  }
  assert.equal(deleted, 0, 'R2-P1-09: Backspace MUST be blocked while modal overlay is open');

  unbind();
  compare.dispose();
  studio.dispose();
});

test('R3-P1-01 & R3-P1-03: fast Compare release bypasses stale in-flight compile, and HTTP 500 blocks fake live PNG export', async () => {
  const project = makeProject();
  const studio = createStudioRuntime();
  studio.actions.appOpened({ projectId: project.id, projects: [project] });
  const { host, currentVersion } = createRecordingHost();
  const payloadHydrator = createCompiledPayloadHydrator();

  // Seed clean V1 -> V2 compare pair + server sessionHistory so Compare is available even while V3 compiles
  studio.contexts.stage.in.sessionSynced(
    buildStageSessionSyncEvent(
      {
        rev: 2,
        history: [
          { id: 'b1', rev: 1, atMs: 100, label: 'Init', by: 'user', author: 'user' },
          { id: 'b2', rev: 2, atMs: 200, label: 'Edit', by: 'user', author: 'user' },
        ],
      } as never,
      'http://127.0.0.1:0/sessions/test',
    ),
  );
  payloadHydrator.apply({
    compiled: { payload: { version: 'V1' } },
    pcPath: 'screen.pc',
    projectId: project.id,
    host,
    state: studio.getState(),
    studio,
  });
  payloadHydrator.apply({
    compiled: { payload: { version: 'V2' } },
    pcPath: 'screen.pc',
    projectId: project.id,
    host,
    state: studio.getState(),
    studio,
  });
  assert.equal(currentVersion(), 'V2');

  let resolveV3!: (res: Response) => void;
  let resolveV4!: (res: Response) => void;
  let compileHttpCalls = 0;
  let force500 = false;
  const fetchImpl = (async (url: string) => {
    if (String(url).includes('/history/beats')) {
      return new Response(
        JSON.stringify({
          ok: true,
          liveBeatId: 'b2',
          refs: { main: 'b2' },
          beats: [
            { id: 'b1', rev: 1, atMs: 100, label: 'Beat 1', author: 'user', kind: 'commit' },
            { id: 'b2', rev: 2, atMs: 200, label: 'Beat 2', author: 'user', kind: 'commit', parentId: 'b1' },
          ],
        }),
        { status: 200, headers: { 'content-type': 'application/json' } },
      );
    }
    compileHttpCalls += 1;
    if (force500) {
      return new Response('boom', { status: 500 });
    }
    if (compileHttpCalls === 1) {
      return await new Promise<Response>((r) => {
        resolveV3 = r;
      });
    }
    return await new Promise<Response>((r) => {
      resolveV4 = r;
    });
  }) as unknown as typeof fetch;

  const client = new DotworkSessionClient({
    endpoint: 'http://127.0.0.1:0/sessions/test',
    fetchImpl,
  });

  const previewLease = createCanvasPreviewLease({
    studio,
    payloadHydrator,
    getSessionClient: () => client,
    getHost: () => host,
    getActivePcPath: () => 'screen.pc',
  });
  const compare = createCanvasCompareController({
    studio,
    payloadHydrator,
    previewLease,
    getSessionClient: () => client,
    getHost: () => host,
    getActivePcPath: () => 'screen.pc',
    isHistoryReelActive: () => false,
  });

  // 1. Live V3 compile starts (marks cache stale as wsSessionSync does) while HTTP #1 is pending
  payloadHydrator.markLivePatched('screen.pc');
  const v3Gen = payloadHydrator.nextGen();
  const v3Promise = client.compilePcFile('screen.pc', { bypassInFlight: true });

  // 2. Fast Compare tap & release BEFORE HTTP #1 resolves -> MUST issue fresh HTTP #2 (NOT coalesce onto #1!)
  assert.equal(compare.startHold(), true);
  compare.endHold();
  assert.equal(compileHttpCalls, 2, 'R3-P1-01: authoritative restore MUST bypass older in-flight HTTP compile');

  // Resolve HTTP #1 (V3) first (its hydrator gen was invalidated by acquire), then resolve HTTP #2 (V4)
  resolveV3(
    new Response(
      JSON.stringify({ ok: true, compiled: { targetId: 'html', payload: { version: 'V3' }, nodes: [], diagnostics: [] } }),
      { status: 200, headers: { 'content-type': 'application/json' } },
    ),
  );
  await v3Promise;
  assert.equal(payloadHydrator.isCurrent(v3Gen), false);

  resolveV4(
    new Response(
      JSON.stringify({ ok: true, compiled: { targetId: 'html', payload: { version: 'V4' }, nodes: [], diagnostics: [] } }),
      { status: 200, headers: { 'content-type': 'application/json' } },
    ),
  );
  await previewLease.whenSettled();
  assert.equal(currentVersion(), 'V4', 'R3-P1-01: host settles on fresh V4, never stuck on V2 or V3');

  // 3. R3-P1-03: Enter Compare, mark live dirty, return HTTP 500 during Export -> MUST fail Export!
  payloadHydrator.apply({
    compiled: { payload: { version: 'V5' } },
    pcPath: 'screen.pc',
    projectId: project.id,
    host,
    state: studio.getState(),
    studio,
  });
  assert.equal(compare.startHold(), true);
  assert.equal(currentVersion(), 'V4');
  payloadHydrator.markLivePatched('screen.pc');
  previewLease.markLiveDirty();
  force500 = true;

  let captureCalls = 0;
  const exportDrawer = createCodeExportDrawerController({
    studio,
    engineRegistry: new RenderEngineRegistry(),
    getSessionClient: () => client,
    getHost: () => host,
    getActivePcPath: () => 'screen.pc',
    exportDotwork: async () => null,
    capturePreviewPngAsync: async () => {
      captureCalls += 1;
      return 'data:image/png;base64,iVBORw0KGgo=';
    },
    ensureLiveCanvas: () => previewLease.ensureLive(),
  });
  exportDrawer.open('frame:png');
  await new Promise((r) => setTimeout(r, 25));

  assert.equal(captureCalls, 0, 'R3-P1-03: failed live restore MUST block PNG capture');
  const exportView = exportDrawer.getSnapshot();
  assert.equal(exportView.loading, false, 'R3-P1-03: drawer MUST exit loading on failed restore');
  assert.ok(exportView.errorText.includes('Failed to restore live canvas'), exportView.errorText);

  exportDrawer.dispose();
  compare.dispose();
  studio.dispose();
});

test('R3-P1-02 & R3-P1-04: Export awaits History Reel live hydration, and staging preview enrolls in coordinator', async () => {
  const project = makeProject();
  const studio = createStudioRuntime();
  studio.actions.appOpened({ projectId: project.id, projects: [project] });
  const { host, currentVersion } = createRecordingHost();
  const payloadHydrator = createCompiledPayloadHydrator();

  let resolveHistoryLive!: (val: unknown) => void;
  const mockClient = {
    async getHistoryBeats() {
      return {
        liveBeatId: 'b2',
        refs: { main: 'b2' },
        beats: [
          { id: 'b1', rev: 1, atMs: 100, label: 'Beat 1', author: 'user', kind: 'commit' },
          { id: 'b2', rev: 2, atMs: 200, label: 'Beat 2', author: 'user', kind: 'commit', parentId: 'b1' },
        ],
      };
    },
    async getHistoryPatchTape() {
      return { initialOutput: null, steps: [] };
    },
    async compileHistoryBeat(beatId: string) {
      return { payload: { version: `History-${beatId}` }, mountedArtifacts: {} };
    },
    async compilePcFile() {
      return await new Promise((resolve) => {
        resolveHistoryLive = resolve;
      });
    },
  } as unknown as DotworkSessionClient;

  const historyReel = createHistoryReelController({
    group: studio.group,
    studio,
    payloadHydrator,
    sessionClient: mockClient,
    getHost: () => host,
    getActiveCanvasPath: () => 'screen.pc',
  });

  const previewLease = createCanvasPreviewLease({
    studio,
    payloadHydrator,
    getSessionClient: () => mockClient,
    getHost: () => host,
    getActivePcPath: () => 'screen.pc',
    isHistoryReelActive: () => historyReel.isActive(),
    dismissHistoryReel: () => historyReel.dismissAndWaitForLive(),
    waitForHistoryHydration: () => historyReel.waitForLiveHydration(),
  });

  // 1. Enter History Reel and scrub to B1
  await historyReel.actions.enterHistoryMode({ canvasPath: 'screen.pc' });
  await new Promise((r) => setTimeout(r, 25));
  historyReel.actions.seekToIndex(0);
  await new Promise((r) => setTimeout(r, 25));
  assert.equal(currentVersion(), 'History-b1');

  // 2. Request PNG Export while History is active and live compile is delayed
  let capturedVersion: string | null = null;
  const exportDrawer = createCodeExportDrawerController({
    studio,
    engineRegistry: new RenderEngineRegistry(),
    getSessionClient: () => mockClient,
    getHost: () => host,
    getActivePcPath: () => 'screen.pc',
    exportDotwork: async () => null,
    capturePreviewPngAsync: async () => {
      capturedVersion = currentVersion();
      return 'data:image/png;base64,iVBORw0KGgo=';
    },
    ensureLiveCanvas: () => previewLease.ensureLive(),
  });
  exportDrawer.open('frame:png');
  await new Promise((r) => setTimeout(r, 20));
  assert.equal(capturedVersion, null, 'R3-P1-02: Export MUST wait for History live hydration before capturing');

  resolveHistoryLive({ targetId: 'html', payload: { version: 'Live-After-History' }, nodes: [], diagnostics: [] });
  await new Promise((r) => setTimeout(r, 25));
  assert.equal(
    capturedVersion,
    'Live-After-History',
    'R3-P1-02: Export MUST capture restored live canvas, never historical Beat 1',
  );

  // 3. R3-P1-04: Staging AI variation preview enrolls in coordinator and restores baseline on ensureLive()
  studio.contexts.session.in.stagingUpdated({
    staging: {
      baseRev: 1,
      previewingId: null,
      proposals: [
        {
          id: 'stg-1',
          label: 'Warm Pass',
          rationale: 'Warmer palette',
          patch: {},
        },
      ],
    } as never,
  });
  const previewHistory: Array<string | null> = [];
  const variations = createVariationsGalleryController({
    studio,
    payloadHydrator,
    previewLease,
    getSessionClient: () => null,
    getHost: () => host,
    getActivePcPath: () => 'screen.pc',
    onPreviewVariation: async (id) => {
      previewHistory.push(id);
      studio.contexts.session.in.stagingPreviewChanged({ previewingId: id });
    },
    onKeepVariation: async () => undefined,
    onDismissVariations: async () => {},
    onRecordRecentEdit: () => {},
  });
  variations.open();
  variations.ctx.in.tilePreviewClicked({ id: 'stg-1' });
  await new Promise((r) => setTimeout(r, 15));
  assert.equal(previewLease.getOwner(), 'variations', 'R3-P1-04: staging preview MUST hold coordinator lease');
  assert.deepEqual(previewHistory, ['stg-1']);

  const ensureRes = await previewLease.ensureLive();
  assert.equal(ensureRes.ok, true);
  assert.deepEqual(
    previewHistory,
    ['stg-1', null],
    'R3-P1-04: ensureLive() MUST clear staging variation preview baseline',
  );

  variations.dispose();
  exportDrawer.dispose();
  historyReel.dispose();
  studio.dispose();
});
