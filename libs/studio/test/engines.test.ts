import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import { createMachine } from '../src/app/machineTypes.ts';
import { createFakeStageHost } from '@dotwork/particle-host/protocol';
import type { BookDocument, RenderedEntity } from '@dotwork/particle-host/protocol';
import { initialState, type DotworkState } from '../src/app/state.ts';
import type { DotworkEvent } from '../src/app/events.ts';
import { rootReducer } from '../src/app/reducer.ts';
import { catalogEngine, type CatalogEngineDeps } from '../src/domains/catalog/engine.ts';
import { stageEngine, type StageEngineDeps } from '../src/domains/stage/engine.ts';
import { designerEngine, type DesignerEngineDeps } from '../src/domains/designer/engine.ts';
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
    const machine = createMachine<DotworkState, DotworkEvent, CatalogEngineDeps & StageEngineDeps>({
      reducer: rootReducer,
      engines: [catalogEngine, stageEngine],
      initialState,
      deps: {
        getStageHost: () => fakeHost,
        loadBook: async () => ({ book: BOOK, sceneIndex: 0 }),
      },
    });

    machine.dispatch({ type: 'ui/appOpened', projectId: 'yang-yin', projects: [PROJ] });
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
    machine.dispatch({
      type: 'designer/patchProposed',
      callId: 'c1',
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
    machine.dispatch({ type: 'ui/playToggled' });
    assert.equal(fakeHost.commands.at(-1)?.kind, 'setPlaying');
    machine.dispose();
  });

  it('dispatches sessionTurn with zero-ms capture skip when host lacks supportsFrameCapture', async () => {
    const fakeHost = createFakeStageHost();
    const seenTurns: Array<{ prompt: string; frames: string[] }> = [];
    const t0 = Date.now();

    const machine = createMachine<
      DotworkState,
      DotworkEvent,
      CatalogEngineDeps & StageEngineDeps & DesignerEngineDeps
    >({
      reducer: rootReducer,
      engines: [catalogEngine, stageEngine, designerEngine],
      initialState,
      deps: {
        getStageHost: () => fakeHost,
        loadBook: async () => ({ book: BOOK, sceneIndex: 0 }),
        supportsFrameCapture: () => false,
        sessionStatus: async () => ({ ready: true, provider: 'anthropic', model: 'claude' }),
        sessionTurn: async (prompt, frames) => {
          seenTurns.push({ prompt, frames });
          return { reply: 'Made Sun smaller and warmer.', provider: 'anthropic', model: 'claude' };
        },
      },
    });

    machine.dispatch({ type: 'ui/appOpened', projectId: 'yang-yin', projects: [PROJ] });
    await new Promise((r) => setTimeout(r, 15));
    fakeHost.emit({
      kind: 'documentLoaded',
      sceneIndex: 0,
      entities: ENTITIES,
      rects: { sun: ENTITIES[0].normRect, moon: ENTITIES[1].normRect },
      palette: [],
      instanceCount: 10000,
    });

    machine.dispatch({ type: 'ui/entitySelected', entityId: 'sun' });
    machine.dispatch({
      type: 'ui/messageSubmitted',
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

    const machine = createMachine<
      DotworkState,
      DotworkEvent,
      CatalogEngineDeps & StageEngineDeps & DesignerEngineDeps
    >({
      reducer: rootReducer,
      engines: [catalogEngine, stageEngine, designerEngine],
      initialState,
      deps: {
        getStageHost: () => fakeHost,
        loadBook: async () => ({ book: BOOK, sceneIndex: 0 }),
        supportsFrameCapture: () => false,
        sessionStatus: async () => ({ ready: true, provider: 'anthropic', model: 'claude' }),
        sessionTurn: async (prompt: string) => {
          seenTurns.push(prompt);
          return { reply: 'ok' };
        },
      },
    });

    machine.dispatch({ type: 'ui/appOpened', projectId: 'yang-yin', projects: [PROJ] });
    await new Promise((r) => setTimeout(r, 15));

    // Attach a live external agent collaborator
    machine.dispatch({
      type: 'session/collaboratorsUpdated',
      collaborators: [{ id: 'mcp:claude', kind: 'agent', name: 'Claude' }],
    });

    // In default 'auto' mode with live external agent, built-in designer stays passive
    machine.dispatch({
      type: 'ui/messageSubmitted',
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
    machine.dispatch({ type: 'ui/responderModeSelected', mode: 'built-in' });
    machine.dispatch({
      type: 'ui/messageSubmitted',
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
    machine.dispatch({ type: 'session/collaboratorsUpdated', collaborators: [] });
    machine.dispatch({ type: 'ui/responderModeSelected', mode: 'room-only' });
    machine.dispatch({
      type: 'ui/messageSubmitted',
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
});
