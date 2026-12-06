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
});
