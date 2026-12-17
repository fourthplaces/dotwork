import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import { createStudioRuntime } from '../src/studio/studioRuntime.ts';
import { createFakeStageHost } from '@dotwork/particle-host/protocol';
import type { BookDocument, RenderedEntity } from '@dotwork/particle-host/protocol';
import type { ProjectSummary } from '../src/domains/workspace/state.ts';

const PROJ: ProjectSummary = {
  id: 'yang-yin',
  title: 'Pure Yang & Yin',
  collectionTitle: 'Foundations',
  bookId: 'reflections',
  sceneIndex: 0,
  defaultLook: 'brushed',
  pipeline: { canvas: true },
};

const BOOK: BookDocument = {
  name: 'Pure Yang & Yin',
  entities: {
    sun: { shape: 'orb' },
    moon: { shape: 'orb' },
  },
  scenes: [
    {
      name: 'main',
      holds: {
        sun: { at: [-0.2, 0], size: 0.3 },
        moon: { at: [0.2, 0], size: 0.3 },
      },
    },
  ],
};

const ENTITIES: RenderedEntity[] = [
  {
    id: 'sun',
    name: 'Sun',
    color: '#f5d796',
    dots: 5000,
    indent: 0,
    bodyShape: 'orb',
    at: [-0.2, 0],
    size: 0.3,
    isBackdrop: false,
    normRect: { x: 0.2, y: 0.3, width: 0.2, height: 0.3 },
  },
  {
    id: 'moon',
    name: 'Moon',
    color: '#9db4d8',
    dots: 5000,
    indent: 0,
    bodyShape: 'orb',
    at: [0.2, 0],
    size: 0.3,
    isBackdrop: false,
    normRect: { x: 0.6, y: 0.3, width: 0.2, height: 0.3 },
  },
];

describe('catalogEngine + stageEngine swap test (FakeStageHost)', () => {
  it('loads book via catalogEngine, sends production-pure setBook via stageEngine, and receives rectsUpdated', async () => {
    const fakeHost = createFakeStageHost();
    const machine = createStudioRuntime({
      autoStartHostEffects: false,
      getStageHost: () => fakeHost,
      loadBook: async () => ({ book: BOOK, sceneIndex: 0 }),
    });

    machine.actions.appOpened({ projectId: 'yang-yin', projects: [PROJ] });
    // Wait a microtask for async loadBook to resolve
    await new Promise((r) => setTimeout(r, 10));

    // Engine sent a pure setDocument command with zero Studio wrapper fields
    const setDocCmds = fakeHost.commands.filter((c) => c.kind === 'setDocument');
    assert.equal(setDocCmds.length, 1);
    assert.deepEqual(
      Object.keys((setDocCmds[0].document as BookDocument).scenes[0].holds ?? {}).sort(),
      ['moon', 'sun'],
    );

    // Host emits documentLoaded with rects -> flows straight into canonical state
    fakeHost.emit({
      kind: 'documentLoaded',
      sceneIndex: 0,
      entities: ENTITIES,
      rects: { sun: ENTITIES[0].normRect, moon: ENTITIES[1].normRect },
      palette: [{ hex: '#f5d796', entities: ['sun'] }],
      instanceCount: 10000,
    });
    assert.equal(machine.getState().stage.entities.length, 2);
    assert.deepEqual(machine.getState().stage.rects.sun, ENTITIES[0].normRect);

    // Applying an AI designer patch re-projects Book and sends updated setDocument
    machine.actions.proposePatch({
      projectId: 'yang-yin',
      patch: {
        ops: [{ op: 'update_hold', entityId: 'sun', hold: { at: [0.1, -0.1], size: 0.45 } }],
      },
    });
    const setDocCmds2 = fakeHost.commands.filter((c) => c.kind === 'setDocument');
    assert.equal(setDocCmds2.length, 2);
    assert.deepEqual((setDocCmds2[1].document as BookDocument).scenes[0].holds?.sun?.at, [0.1, -0.1]);
    assert.equal((setDocCmds2[1].document as BookDocument).scenes[0].holds?.sun?.size, 0.45);

    // Toggling play sends setPlaying command cleanly
    machine.contexts.stage.in.playToggled();
    assert.equal(fakeHost.commands.at(-1)?.kind, 'setPlaying');
    machine.dispose();
  });

  it('dispatches sessionTurn with zero-ms capture skip when host lacks supportsFrameCapture', async () => {
    const fakeHost = createFakeStageHost();
    const seenTurns: Array<{ prompt: string; frames: string[] }> = [];
    const t0 = Date.now();

    const machine = createStudioRuntime({
      autoStartHostEffects: false,
      getStageHost: () => fakeHost,
      loadBook: async () => ({ book: BOOK, sceneIndex: 0 }),
      supportsFrameCapture: () => false,
      sessionStatus: async () => ({ ready: true, provider: 'anthropic', model: 'claude' }),
      sessionTurn: async (prompt, frames) => {
        seenTurns.push({ prompt, frames });
        return { reply: 'Made Sun smaller and warmer.', provider: 'anthropic', model: 'claude' };
      },
    });

    machine.actions.appOpened({ projectId: 'yang-yin', projects: [PROJ] });
    await new Promise((r) => setTimeout(r, 15));
    fakeHost.emit({
      kind: 'documentLoaded',
      sceneIndex: 0,
      entities: ENTITIES,
      rects: { sun: ENTITIES[0].normRect, moon: ENTITIES[1].normRect },
      palette: [],
      instanceCount: 10000,
    });

    machine.actions.selectEntity('sun');
    machine.actions.submitMessage({
      projectId: 'yang-yin',
      text: 'make this smaller please',
      isRule: false,
      entityId: 'sun',
      pinId: null,
      attachments: [],
    });

    await new Promise((r) => setTimeout(r, 30));
    const elapsedMs = Date.now() - t0;

    assert.equal(seenTurns.length, 1);
    assert.equal(seenTurns[0].prompt, 'make this smaller please');
    assert.deepEqual(seenTurns[0].frames, []);
    assert.ok(elapsedMs < 1500, `Expected 0ms capture skip without 4s stall, took ${elapsedMs}ms`);
    assert.equal(
      fakeHost.commands.filter((c) => c.kind === 'captureFrames').length,
      0,
      'Must not send captureFrames when supportsFrameCapture() is false',
    );
    assert.equal(machine.getState().designer.ready, true);

    machine.dispose();
  });

  it('explicit ResponderMode overrides silent collaborator split-brain cleanly', async () => {
    const fakeHost = createFakeStageHost();
    const seenTurns: string[] = [];

    const machine = createStudioRuntime({
      autoStartHostEffects: false,
      getStageHost: () => fakeHost,
      loadBook: async () => ({ book: BOOK, sceneIndex: 0 }),
      supportsFrameCapture: () => false,
      sessionStatus: async () => ({ ready: true, provider: 'anthropic', model: 'claude' }),
      sessionTurn: async (prompt: string) => {
        seenTurns.push(prompt);
        return { reply: 'ok' };
      },
    });

    machine.actions.appOpened({ projectId: 'yang-yin', projects: [PROJ] });
    await new Promise((r) => setTimeout(r, 15));

    // Attach a live external agent collaborator
    machine.contexts.session.in.collaboratorsUpdated({
      collaborators: [{ id: 'mcp:claude', kind: 'agent', name: 'Claude' }],
    });

    // In default 'auto' mode with live external agent, built-in designer stays passive
    machine.actions.submitMessage({
      projectId: 'yang-yin',
      text: 'tighten spacing',
      isRule: false,
      entityId: null,
      pinId: null,
      attachments: [],
    });
    await new Promise((r) => setTimeout(r, 20));
    assert.equal(seenTurns.length, 0);

    // Explicit 'built-in' mode runs built-in fast designer even while Claude is connected
    machine.contexts.designer.in.responderModeChanged({ mode: 'built-in' });
    machine.actions.submitMessage({
      projectId: 'yang-yin',
      text: 'warm up the palette',
      isRule: false,
      entityId: null,
      pinId: null,
      attachments: [],
    });
    await new Promise((r) => setTimeout(r, 20));
    assert.deepEqual(seenTurns, ['warm up the palette']);

    // Explicit 'room-only' mode stays passive even with zero external agents
    machine.contexts.session.in.collaboratorsUpdated({ collaborators: [] });
    machine.contexts.designer.in.responderModeChanged({ mode: 'room-only' });
    machine.actions.submitMessage({
      projectId: 'yang-yin',
      text: 'note for design review tomorrow',
      isRule: false,
      entityId: null,
      pinId: null,
      attachments: [],
    });
    await new Promise((r) => setTimeout(r, 20));
    assert.equal(seenTurns.length, 1);

    machine.dispose();
  });

  it('stageHostBridge owns single-writer surface resize across Preview Mobile <-> Design and quantized setViewport', () => {
    const fakeHost = createFakeStageHost();
    let surfaceBox = { width: 1440, height: 900 };
    const machine = createStudioRuntime({
      autoStartHostEffects: false,
      getStageHost: () => fakeHost,
      getSurfaceSize: () => surfaceBox,
      getDpr: () => 2,
      loadBook: async () => ({ book: BOOK, sceneIndex: 0 }),
    });

    machine.actions.appOpened({ projectId: 'yang-yin', projects: [PROJ] });
    machine.actions.resizeCanvas({ size: { width: 1440, height: 900 }, viewportWidth: 1440 });

    const resizeCmds = () =>
      fakeHost.commands.filter(
        (c): c is { kind: 'resize'; width: number; height: number; dpr: number } =>
          c.kind === 'resize',
      );
    const viewportCmds = () =>
      fakeHost.commands.filter((c) => c.kind === 'setViewport');

    // Enter Preview Mobile: `.dw-render-layer` shrinks to 390x844 while stage stays 1440x900
    machine.actions.togglePreview(true);
    surfaceBox = { width: 390, height: 844 };
    machine.contexts.studioShell.in.previewViewportChanged({ viewport: 'mobile' });
    machine.actions.syncSurfaceSize(); // duplicate call must be deduplicated
    assert.deepEqual(resizeCmds().at(-1), { kind: 'resize', width: 390, height: 844, dpr: 2 });
    const countAfterMobile = resizeCmds().length;
    machine.actions.syncSurfaceSize();
    assert.equal(resizeCmds().length, countAfterMobile);

    // Exit Preview back to Design: `.dw-render-layer` expands back to 1440x900 and MUST restore resize
    surfaceBox = { width: 1440, height: 900 };
    machine.actions.togglePreview(false);
    machine.actions.syncSurfaceSize();
    assert.deepEqual(resizeCmds().at(-1), { kind: 'resize', width: 1440, height: 900, dpr: 2 });

    // Panning at 100% zoom emits ZERO setViewport commands; zooming past 125% emits quantized zoom
    const vpBeforePan = viewportCmds().length;
    machine.actions.panCanvas({ delta: { x: 40, y: -25 }, mousePosition: { x: 720, y: 450 } });
    machine.actions.panCanvas({ delta: { x: -12, y: 18 }, mousePosition: { x: 720, y: 450 } });
    assert.equal(viewportCmds().length, vpBeforePan);

    machine.actions.panCanvas({
      delta: { x: 0, y: 0 },
      zoomFactor: 2,
      mousePosition: { x: 720, y: 450 },
    });
    const lastVp = viewportCmds().at(-1);
    assert.equal(lastVp?.kind, 'setViewport');
    assert.equal((lastVp as { zoom?: number }).zoom, 2);

    machine.dispose();
  });

  it('deferred startHostEffects + initialSessionSnapshot skips duplicate GET snapshot and redundant pcInterface fetches', async () => {
    let getSnapshotCalls = 0;
    let getPcInterfaceCalls = 0;
    const pcTreeSink: {
      fn: ((tree: import('../src/session/types.ts').PcLayerTree) => void) | null;
    } = { fn: null };
    const fakeSessionClient = {
      endpoint: 'http://127.0.0.1:8659/api/dotwork/sessions/sess-1',
      getSnapshot: async () => {
        getSnapshotCalls += 1;
        throw new Error('should not re-fetch snapshot when initialSessionSnapshot is provided');
      },
      getPcInterface: async (entry?: string) => {
        getPcInterfaceCalls += 1;
        return { entry: entry ?? 'pigment.pc', target: 'html', tokens: [], components: [] };
      },
      subscribeStaging: () => () => {},
      subscribePcTree: (
        _entry: string | null,
        onUpdate: (tree: import('../src/session/types.ts').PcLayerTree) => void,
      ) => {
        pcTreeSink.fn = onUpdate;
        return () => {};
      },
      subscribeRoomThreads: () => () => {},
      subscribeRoomMessages: () => () => {},
      listPcFiles: async () => ({ entries: [], index: null }),
    } as unknown as import('../src/session/client.ts').DotworkSessionClient;

    const bootstrapSnapshot: import('../src/session/types.ts').StudioSessionSnapshot = {
      sessionId: 'sess-1',
      title: 'Mothership Zen',
      engine: 'html',
      activePcPath: 'pigment.pc',
      rev: 12,
      activeDesignId: '',
      canUndo: true,
      canRedo: false,
      historyCursor: 1,
      history: [
        { id: 'b0', rev: 1, atMs: 500, author: 'system', by: 'user', label: 'Initial' },
        { id: 'b1', rev: 12, atMs: 1000, author: 'designer', by: 'user', label: 'Initial edit' },
      ],
      sources: [],
      designs: [],
      activeDesign: null,
    };

    const machine = createStudioRuntime({
      autoStartHostEffects: false,
      sessionClient: fakeSessionClient,
      initialSessionSnapshot: bootstrapSnapshot,
    });

    // Constructing the runtime with `autoStartHostEffects: false` fires ZERO network requests
    // (StrictMode-safe during React render).
    await new Promise((r) => setTimeout(r, 10));
    assert.equal(getSnapshotCalls, 0);
    assert.equal(getPcInterfaceCalls, 0);

    // Calling `startHostEffects()` (even twice) hydrates session history from `bootstrapSnapshot`
    // with 0 `getSnapshot` calls and fetches `getPcInterface` exactly once at `rev: 12`.
    machine.startHostEffects();
    machine.startHostEffects();
    await new Promise((r) => setTimeout(r, 15));

    assert.equal(getSnapshotCalls, 0);
    assert.equal(getPcInterfaceCalls, 1);
    assert.equal(machine.getState().stage.sessionCanUndo, true);
    assert.equal(machine.getState().stage.sessionHistory.length, 1);

    // Arriving LiveView pc-tree at the same `rev: 12` must NOT trigger a second `getPcInterface` call.
    pcTreeSink.fn?.({
      entry: 'pigment.pc',
      target: 'html',
      revision: 12,
      nodes: [],
    });
    await new Promise((r) => setTimeout(r, 10));
    assert.equal(getPcInterfaceCalls, 1);

    machine.dispose();
  });
});
