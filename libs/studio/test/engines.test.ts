import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import { createMachine } from '@fourthplaces/machine';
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

    // Engine sent a pure setBook command with zero Studio wrapper fields
    const setBookCmds = fakeHost.commands.filter((c) => c.kind === 'setBook');
    assert.equal(setBookCmds.length, 1);
    assert.deepEqual(Object.keys(setBookCmds[0].book.scenes[0].holds ?? {}).sort(), ['moon', 'sun']);

    // Host emits bookLoaded with rects -> flows straight into canonical state
    fakeHost.emit({
      kind: 'bookLoaded',
      sceneIndex: 0,
      entities: ENTITIES,
      rects: { sun: ENTITIES[0].normRect, moon: ENTITIES[1].normRect },
      palette: [{ hex: '#f5d796', entities: ['sun'] }],
      dotCount: 10000,
    });
    assert.equal(machine.getState().stage.entities.length, 2);
    assert.deepEqual(machine.getState().stage.rects.sun, ENTITIES[0].normRect);

    // Applying an AI designer patch re-projects Book and sends updated setBook
    machine.dispatch({
      type: 'designer/patchProposed',
      callId: 'c1',
      projectId: 'yang-yin',
      patch: {
        ops: [{ op: 'update_hold', entityId: 'sun', hold: { at: [0.1, -0.1], size: 0.45 } }],
      },
    });
    const setBookCmds2 = fakeHost.commands.filter((c) => c.kind === 'setBook');
    assert.equal(setBookCmds2.length, 2);
    assert.deepEqual(setBookCmds2[1].book.scenes[0].holds?.sun?.at, [0.1, -0.1]);
    assert.equal(setBookCmds2[1].book.scenes[0].holds?.sun?.size, 0.45);

    // Toggling play sends setPlaying command cleanly
    machine.dispatch({ type: 'ui/playToggled' });
    assert.equal(fakeHost.commands.at(-1)?.kind, 'setPlaying');
    machine.dispose();
  });

  it('sends message + entity scope to /api/designer/turn and applies backend holds/look patches live', async () => {
    const fakeHost = createFakeStageHost();
    const seenPayloads: Array<Record<string, unknown>> = [];
    const mockFetch = (async (url: string | URL | Request, init?: RequestInit) => {
      const u = String(url);
      if (u.endsWith('/api/designer/status')) {
        return new Response(JSON.stringify({ ready: true, provider: 'anthropic', model: 'claude' }), { status: 200 });
      }
      if (u.endsWith('/api/designer/turn')) {
        const body = JSON.parse(String(init?.body ?? '{}')) as Record<string, unknown>;
        seenPayloads.push(body);
        if (body.phase === 'act') {
          return new Response(
            JSON.stringify({
              ok: true,
              reply: 'Made Sun smaller and warmer.',
              patch: {
                look: 'luminous',
                holds: { sun: { size: 0.2, color: '#ffaa33' } },
              },
            }),
            { status: 200 },
          );
        }
        return new Response(JSON.stringify({ ok: true, reply: 'Looks balanced now.', patch: null }), { status: 200 });
      }
      return new Response('{}', { status: 404 });
    }) as typeof fetch;

    // Respond immediately to captureFrames so the test runs fast
    const origSend = fakeHost.send.bind(fakeHost);
    const wrappedHost = {
      ...fakeHost,
      send: (cmd: Parameters<typeof origSend>[0]) => {
        origSend(cmd);
        if (cmd.kind === 'captureFrames') {
          fakeHost.emit({
            kind: 'framesCaptured',
            requestId: cmd.requestId,
            frames: cmd.times.map(() => 'data:image/jpeg;base64,AA=='),
          });
        }
      },
    };

    const machine = createMachine<
      DotworkState,
      DotworkEvent,
      CatalogEngineDeps & StageEngineDeps & DesignerEngineDeps
    >({
      reducer: rootReducer,
      engines: [catalogEngine, stageEngine, designerEngine],
      initialState,
      deps: {
        getStageHost: () => wrappedHost,
        loadBook: async () => ({ book: BOOK, sceneIndex: 0 }),
        fetchFn: mockFetch,
      },
    });

    machine.dispatch({ type: 'ui/appOpened', projectId: 'yang-yin', projects: [PROJ] });
    await new Promise((r) => setTimeout(r, 15));
    fakeHost.emit({
      kind: 'bookLoaded',
      sceneIndex: 0,
      entities: ENTITIES,
      rects: { sun: ENTITIES[0].normRect, moon: ENTITIES[1].normRect },
      palette: [],
      dotCount: 10000,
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

    // Wait for pass 1 + 260ms settle + pass 2 review
    await new Promise((r) => setTimeout(r, 360));

    assert.equal(seenPayloads.length, 2);
    assert.equal(seenPayloads[0].phase, 'act');
    assert.equal(seenPayloads[0].message, 'make this smaller please');
    assert.deepEqual(seenPayloads[0].scope, { kind: 'entity', entityId: 'sun', entityName: 'Sun' });
    assert.equal(seenPayloads[1].phase, 'review');

    // StageHost received updated setBook with sun.size = 0.2 and look = 'luminous'
    const setBooks = fakeHost.commands.filter((c) => c.kind === 'setBook');
    assert.ok(setBooks.length >= 2);
    const latest = setBooks.at(-1)!;
    assert.equal(latest.book.scenes[0].holds?.sun?.size, 0.2);
    assert.equal(latest.style?.look, 'luminous');

    machine.dispose();
  });
});
