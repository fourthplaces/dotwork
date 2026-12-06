import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import {
  createConversationLiveView,
  httpLiveView,
  orderedList,
  watchLiveView,
  type Frame,
  type Snapshot,
  type Splice,
} from '../src/session/liveViews.ts';
import { DotworkSessionClient } from '../src/session/client.ts';
import type { SessionConversationMessage } from '../src/session/types.ts';

function sseResponse(frames: unknown[]): Response {
  const encoder = new TextEncoder();
  const body = new ReadableStream<Uint8Array>({
    start(controller) {
      for (const frame of frames) {
        controller.enqueue(encoder.encode(`data: ${JSON.stringify(frame)}\n\n`));
      }
      controller.close();
    },
  });
  return new Response(body, {
    status: 200,
    headers: { 'content-type': 'text/event-stream' },
  });
}

describe('Studio @fourthplaces/live-view client', () => {
  it('reads signed JSON snapshots and streams Replace -> orderedList Patch -> Unchanged -> Revoke', async () => {
    const seenUrls: string[] = [];
    const seenAccepts: string[] = [];

    const m1: SessionConversationMessage = {
      id: 'm1',
      role: 'user',
      author: 'designer',
      text: 'Warm up the lantern glow',
      atMs: 1000,
    };
    const m2: SessionConversationMessage = {
      id: 'm2',
      role: 'assistant',
      author: 'designer-ai',
      text: 'Raised ambient warmth to 0.78.',
      atMs: 2000,
    };

    const fakeFetch: typeof globalThis.fetch = async (input, init) => {
      const url = String(input);
      const accept = new Headers(init?.headers).get('accept') ?? '';
      seenUrls.push(url);
      seenAccepts.push(accept);

      if (accept === 'application/json') {
        const snap: Snapshot<SessionConversationMessage[]> = {
          cursor: 'cur-1',
          value: [m1],
        };
        return new Response(JSON.stringify(snap), {
          status: 200,
          headers: { 'content-type': 'application/json' },
        });
      }

      const frames: Frame<SessionConversationMessage[], Splice<SessionConversationMessage>[]>[] = [
        { type: 'replace', cursor: 'cur-1', value: [m1] },
        {
          type: 'patch',
          base: 'cur-1',
          cursor: 'cur-2',
          patch: [{ index: 1, deleteCount: 0, insert: [m2] }],
        },
        { type: 'unchanged', cursor: 'cur-2' },
        { type: 'revoke' },
      ];
      return sseResponse(frames);
    };

    const view = createConversationLiveView('http://127.0.0.1:41234/live/conv', fakeFetch);

    // 1. JSON snapshot read
    const snap = await view.read({ thread: 'main' });
    assert.equal(snap.cursor, 'cur-1');
    assert.deepEqual(snap.value, [m1]);
    assert.equal(seenAccepts[0], 'application/json');
    assert.ok(seenUrls[0]?.includes('thread=main'));

    // 2. Streaming watchLiveView folds Replace -> Patch -> Unchanged -> Revoke via reduceFrame
    const received: Snapshot<SessionConversationMessage[]>[] = [];
    let revoked = false;
    await new Promise<void>((resolve) => {
      watchLiveView(view, { thread: 'main' }, {
        onSnapshot: (s) => received.push(s),
        onRevoked: () => {
          revoked = true;
          resolve();
        },
      });
    });

    assert.equal(revoked, true);
    assert.equal(received.length, 3);
    assert.equal(received[0]?.cursor, 'cur-1');
    assert.equal(received[0]?.value.length, 1);
    assert.equal(received[1]?.cursor, 'cur-2');
    assert.deepEqual(
      received[1]?.value.map((m) => m.id),
      ['m1', 'm2'],
    );
    assert.equal(received[2]?.cursor, 'cur-2');
    assert.equal(received[2]?.value.length, 2);
  });

  it('derives LiveView URLs cleanly from DotworkSessionClient without hardcoded paths', async () => {
    const requested: string[] = [];
    const client = new DotworkSessionClient({
      endpoint: 'http://127.0.0.1:45555/api/dotwork/sessions/sess-9',
      fetchImpl: async (input) => {
        requested.push(String(input));
        return new Response(JSON.stringify({ cursor: 'c0', value: [] }), {
          status: 200,
          headers: { 'content-type': 'application/json' },
        });
      },
    });

    await client.conversationLiveView().read({ thread: 'main' });
    await client.stagingLiveView().read({});
    await client.pcTreeLiveView().read({ entry: 'scene.pc' });
    await client.feedbackLiveView().read({ status: 'open', limit: 25 });

    assert.equal(
      requested[0],
      'http://127.0.0.1:45555/api/dotwork/live/sessions/sess-9/conversation?thread=main',
    );
    assert.equal(
      requested[1],
      'http://127.0.0.1:45555/api/dotwork/live/sessions/sess-9/staging',
    );
    assert.equal(
      requested[2],
      'http://127.0.0.1:45555/api/dotwork/live/sessions/sess-9/pc-tree?entry=scene.pc',
    );
    assert.equal(
      requested[3],
      'http://127.0.0.1:45555/api/dotwork/live/feedback?status=open&limit=25',
    );

    // Smoke test generic httpLiveView with orderedList codec
    const generic = httpLiveView<Record<string, never>, Array<{ id: string }>, Splice<{ id: string }>[]>(
      'http://127.0.0.1:45555/custom',
      orderedList((x) => x.id),
      async () =>
        new Response(JSON.stringify({ cursor: 'cx', value: [{ id: 'a' }] }), {
          status: 200,
          headers: { 'content-type': 'application/json' },
        }),
    );
    const gSnap = await generic.read({});
    assert.equal(gSnap.cursor, 'cx');
  });
});
