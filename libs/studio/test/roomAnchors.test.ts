import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { createMachine } from '@fourthplaces/machine';
import { buildHtmlPinAnchor, resolveHtmlPinWorldPosition } from '../src/session/roomAnchors.ts';
import { initialState, type DotworkState } from '../src/app/state.ts';
import type { DotworkEvent } from '../src/app/events.ts';
import { rootReducer } from '../src/app/reducer.ts';
import type { PcGraphInterface } from '../src/session/types.ts';

const MOCK_IFACE: PcGraphInterface = {
  entry: 'studio-showcase.pc',
  target: 'html',
  tokens: [],
  components: [
    {
      name: 'LeftSidebarCanvas',
      file: 'studio-showcase.pc',
      isPublic: true,
      rootTag: 'div',
      rootSourceId: 'comp-left',
      props: [],
      variants: [],
      slots: [],
    },
    {
      name: 'HomeGalleryCanvas',
      file: 'studio-showcase.pc',
      isPublic: true,
      rootTag: 'div',
      rootSourceId: 'comp-home',
      props: [],
      variants: [],
      slots: [],
    },
  ],
};

describe('Room HTML pin anchoring & thread projection', () => {
  it('glues HTML pins to artboards across drags and marks deleted anchors orphaned', () => {
    const initialRects = {
      'frame:0': { x: 32, y: 32, width: 276, height: 245 },
      'frame:1': { x: 32, y: 400, width: 580, height: 320 },
    };

    const anchor = buildHtmlPinAnchor({
      worldX: 322,
      worldY: 560,
      entityId: null,
      rects: initialRects,
      pcInterface: MOCK_IFACE,
    });
    assert.equal(anchor.component, 'HomeGalleryCanvas');
    assert.equal(anchor.file, 'studio-showcase.pc');
    assert.deepEqual(anchor.localUv, [0.5, 0.5]);

    const movedRects = {
      'frame:0': { x: 32, y: 32, width: 276, height: 245 },
      'frame:1': { x: 232, y: 500, width: 580, height: 320 },
    };
    const moved = resolveHtmlPinWorldPosition({
      anchor,
      rects: movedRects,
      pcInterface: MOCK_IFACE,
    });
    assert.equal(moved.worldX, 522);
    assert.equal(moved.worldY, 660);
    assert.equal(moved.orphaned, false);

    const orphaned = resolveHtmlPinWorldPosition({
      anchor: { ...anchor, orphaned: true },
      rects: movedRects,
      pcInterface: MOCK_IFACE,
    });
    assert.equal(orphaned.worldX, 322);
    assert.equal(orphaned.worldY, 560);
    assert.equal(orphaned.orphaned, true);
  });

  it('projects Room threads + messages live and never auto-resolves pins on reply', () => {
    const m = createMachine<DotworkState, DotworkEvent>({
      reducer: rootReducer,
      engines: [],
      initialState,
      deps: {},
    });

    m.dispatch({
      type: 'notes/roomSynced',
      projectId: 'studio-ui',
      threads: [
        {
          id: 'pin-1',
          anchor: {
            surface: 'html',
            file: 'studio-showcase.pc',
            component: 'HomeGalleryCanvas',
            localUv: [0.5, 0.5],
            worldFallback: [322, 560],
            orphaned: false,
          },
          status: 'open',
          version: 1,
          createdBy: { id: 'human:craig', kind: 'human', name: 'Craig' },
          createdAtMs: 1000,
          updatedAtMs: 1000,
          activeClaim: {
            holder: 'mcp:antigravity',
            leaseId: 'lease-1',
            leaseToken: 3,
            expiresAtMs: 9999999999999,
          },
        },
      ],
      messages: [
        {
          id: 'm-1',
          threadId: 'pin-1',
          actor: { id: 'human:craig', kind: 'human', name: 'Craig' },
          text: 'Make this header tighter',
          atMs: 1000,
        },
        {
          id: 'm-2',
          threadId: 'pin-1',
          actor: { id: 'mcp:antigravity', kind: 'agent', name: 'Antigravity' },
          text: 'Tightened gap to spaceMd — how does this feel?',
          atMs: 2000,
        },
      ],
    });

    const pin = m.getState().notes.items.find((n) => n.id === 'pin-1');
    assert.ok(pin);
    assert.equal(pin.resolved, false);
    assert.equal(pin.activeClaim?.holder, 'mcp:antigravity');
    assert.equal(pin.replies.length, 1);
    assert.ok(pin.replies[0]?.text.includes('Antigravity'));

    m.dispatch({
      type: 'designer/turnFinished',
      callId: 'c-1',
      noteId: 'pin-1',
      reply: {
        id: 'r-2',
        author: 'designer',
        text: 'Clarifying question?',
        at: '2026-12-06T00:00:00.000Z',
      },
    });
    assert.equal(m.getState().notes.items.find((n) => n.id === 'pin-1')?.resolved, false);

    m.dispatch({
      type: 'ui/pinResolved',
      threadId: 'pin-1',
      resolved: true,
    });
    assert.equal(m.getState().notes.items.find((n) => n.id === 'pin-1')?.resolved, true);
  });

  it('reconciles optimistic Chat messages with Room main thread in both orderings without duplicates', () => {
    const m = createMachine<DotworkState, DotworkEvent>({
      reducer: rootReducer,
      engines: [],
      initialState,
      deps: {},
    });

    const promptText = 'Shift the scene to warm Golden Dawn washes';
    const replyText = 'Shifted the scene to Golden Dawn and verified the live render.';
    const steps = [{ step: 1, action: 'project_write_pc', label: 'project write pc', ok: true }];

    // Ordering A: ui/messageSubmitted -> notes/roomSynced -> designer/turnFinished -> repeated notes/roomSynced
    m.dispatch({
      type: 'ui/messageSubmitted',
      id: 'local-1',
      projectId: 'watercolor-1',
      entityId: null,
      text: promptText,
      at: '2026-12-08T18:00:00.000Z',
    });
    assert.equal(m.getState().notes.items.length, 1);
    const local1Id = m.getState().notes.items[0]!.id;

    const mainThread = {
      id: 'main',
      anchor: null,
      status: 'open' as const,
      version: 2,
      createdBy: { id: 'human:designer', kind: 'human' as const, name: 'Designer' },
      createdAtMs: 1000,
      updatedAtMs: 2000,
    };
    const roomMsgs = [
      {
        id: 'msg-100',
        threadId: 'main',
        actor: { id: 'human:designer', kind: 'human' as const, name: 'Designer' },
        text: promptText,
        atMs: 1000,
      },
      {
        id: 'msg-101',
        threadId: 'main',
        actor: { id: 'agent:chat', kind: 'agent' as const, name: 'Chat Designer' },
        text: replyText,
        atMs: 2000,
      },
    ];

    m.dispatch({
      type: 'notes/roomSynced',
      projectId: 'watercolor-1',
      threads: [mainThread],
      messages: roomMsgs,
      at: '2026-12-08T18:00:02.000Z',
    });

    assert.equal(m.getState().notes.items.length, 1, 'local optimistic note must merge into Room item');
    assert.equal(m.getState().notes.items[0]?.id, 'msg-100');
    assert.equal(m.getState().notes.items[0]?.clientNoteId, local1Id);
    assert.equal(m.getState().notes.items[0]?.replies.length, 1);

    m.dispatch({
      type: 'designer/turnFinished',
      callId: 'c-1',
      noteId: local1Id,
      reply: {
        id: 'reply-c-1',
        author: 'designer',
        text: replyText,
        at: '2026-12-08T18:00:02.500Z',
        agentSteps: steps,
      },
    });
    assert.equal(m.getState().notes.items.length, 1);
    assert.equal(m.getState().notes.items[0]?.replies.length, 1, 'turnFinished must enrich existing Room reply, not duplicate it');
    assert.deepEqual(m.getState().notes.items[0]?.replies[0]?.agentSteps, steps);

    // Subsequent roomSynced must preserve agentSteps and never re-duplicate
    m.dispatch({
      type: 'notes/roomSynced',
      projectId: 'watercolor-1',
      threads: [mainThread],
      messages: roomMsgs,
      at: '2026-12-08T18:00:03.000Z',
    });
    assert.equal(m.getState().notes.items.length, 1);
    assert.equal(m.getState().notes.items[0]?.replies.length, 1);
    assert.deepEqual(m.getState().notes.items[0]?.replies[0]?.agentSteps, steps);

    // Ordering B: ui/messageSubmitted -> designer/turnFinished -> notes/roomSynced
    const prompt2 = 'Push the wetness slightly higher';
    const reply2 = 'Increased wetness to 0.84.';
    m.dispatch({
      type: 'ui/messageSubmitted',
      id: 'local-2',
      projectId: 'watercolor-1',
      entityId: null,
      text: prompt2,
      at: '2026-12-08T18:01:00.000Z',
    });
    const local2Id = m.getState().notes.items[1]!.id;
    m.dispatch({
      type: 'designer/turnFinished',
      callId: 'c-2',
      noteId: local2Id,
      reply: {
        id: 'reply-c-2',
        author: 'designer',
        text: reply2,
        at: '2026-12-08T18:01:02.000Z',
        agentSteps: steps,
      },
    });
    m.dispatch({
      type: 'notes/roomSynced',
      projectId: 'watercolor-1',
      threads: [mainThread],
      messages: [
        ...roomMsgs,
        {
          id: 'msg-102',
          threadId: 'main',
          actor: { id: 'human:designer', kind: 'human' as const, name: 'Designer' },
          text: prompt2,
          atMs: 3000,
        },
        {
          id: 'msg-103',
          threadId: 'main',
          actor: { id: 'agent:chat', kind: 'agent' as const, name: 'Chat Designer' },
          text: reply2,
          atMs: 4000,
        },
      ],
      at: '2026-12-08T18:01:03.000Z',
    });
    assert.equal(m.getState().notes.items.length, 2);
    assert.equal(m.getState().notes.items[1]?.id, 'msg-102');
    assert.equal(m.getState().notes.items[1]?.replies.length, 1);
    assert.deepEqual(m.getState().notes.items[1]?.replies[0]?.agentSteps, steps);

    // Ordering C (threads-before-messages race):
    // ui/messageSubmitted -> roomSynced (user msg only) -> turnFinished -> roomSynced (still user msg only) -> roomSynced (with agent msg)
    const prompt3 = 'Add subtle warm rim glow';
    const reply3 = 'Added a warm rim glow and verified the render.';
    m.dispatch({
      type: 'ui/messageSubmitted',
      id: 'local-3',
      projectId: 'watercolor-1',
      entityId: null,
      text: prompt3,
      at: '2026-12-08T18:02:00.000Z',
    });
    const local3Id = m.getState().notes.items[2]!.id;
    const msgsWithUser3 = [
      ...roomMsgs,
      {
        id: 'msg-102',
        threadId: 'main',
        actor: { id: 'human:designer', kind: 'human' as const, name: 'Designer' },
        text: prompt2,
        atMs: 3000,
      },
      {
        id: 'msg-103',
        threadId: 'main',
        actor: { id: 'agent:chat', kind: 'agent' as const, name: 'Chat Designer' },
        text: reply2,
        atMs: 4000,
      },
      {
        id: 'msg-104',
        threadId: 'main',
        actor: { id: 'human:designer', kind: 'human' as const, name: 'Designer' },
        text: prompt3,
        atMs: 5000,
      },
    ];
    m.dispatch({
      type: 'notes/roomSynced',
      projectId: 'watercolor-1',
      threads: [mainThread],
      messages: msgsWithUser3,
      at: '2026-12-08T18:02:01.000Z',
    });
    m.dispatch({
      type: 'designer/turnFinished',
      callId: 'c-3',
      noteId: local3Id,
      reply: {
        id: 'reply-c-3',
        author: 'designer',
        text: reply3,
        at: '2026-12-08T18:02:02.000Z',
        agentSteps: steps,
      },
    });
    // Intermediate threads sync before msg-105 arrives must NOT drop reply-c-3's agentSteps
    m.dispatch({
      type: 'notes/roomSynced',
      projectId: 'watercolor-1',
      threads: [mainThread],
      messages: msgsWithUser3,
      at: '2026-12-08T18:02:02.200Z',
    });
    assert.deepEqual(m.getState().notes.items[2]?.replies[0]?.agentSteps, steps);
    // Final roomMessages sync with msg-105 carries agentSteps onto msg-105 cleanly
    m.dispatch({
      type: 'notes/roomSynced',
      projectId: 'watercolor-1',
      threads: [mainThread],
      messages: [
        ...msgsWithUser3,
        {
          id: 'msg-105',
          threadId: 'main',
          actor: { id: 'agent:chat', kind: 'agent' as const, name: 'Chat Designer' },
          text: reply3,
          atMs: 6000,
        },
      ],
      at: '2026-12-08T18:02:02.500Z',
    });
    assert.equal(m.getState().notes.items.length, 3);
    assert.equal(m.getState().notes.items[2]?.replies.length, 1);
    assert.equal(m.getState().notes.items[2]?.replies[0]?.id, 'msg-105');
    assert.deepEqual(m.getState().notes.items[2]?.replies[0]?.agentSteps, steps);
  });
});
