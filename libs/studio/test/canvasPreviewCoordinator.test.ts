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
import type { DotworkSessionClient } from '../src/session/client.ts';
import { createCodeExportDrawerController } from '../src/session/codeExportDrawerController.ts';
import { createCompiledPayloadHydrator } from '../src/session/compiledPayload.ts';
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
