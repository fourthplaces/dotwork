import test from 'node:test';
import assert from 'node:assert/strict';
import { coalesceNextQueuedBatch } from './queue.ts';
import type { QueuedMessage } from './state.ts';

function msg(overrides: Partial<QueuedMessage> & { id: string; text: string }): QueuedMessage {
  return {
    projectId: 'proj-1',
    entityId: null,
    pinId: null,
    attachments: [],
    queuedAt: '2026-12-06T00:00:00.000Z',
    ...overrides,
  };
}

test('coalesceNextQueuedBatch combines a rapid blast in the same scope into one numbered directive', () => {
  const items: QueuedMessage[] = [
    msg({ id: 'q1', text: 'make it wider', entityId: 'card' }),
    msg({
      id: 'q2',
      text: 'actually 16px padding',
      attachments: [{ id: 'a1', name: 'ref.png', url: 'data:image/png;base64,aaa' }],
    }),
    msg({ id: 'q3', text: 'keep the border subtle', entityId: 'cardBorder' }),
  ];

  const batch = coalesceNextQueuedBatch(items, 'proj-1');
  assert.ok(batch);
  assert.equal(batch.matched.length, 3);
  assert.equal(batch.remaining.length, 0);
  assert.equal(
    batch.combinedText,
    '1) make it wider\n2) actually 16px padding\n3) keep the border subtle',
  );
  assert.equal(batch.entityId, 'cardBorder');
  assert.equal(batch.combinedAttachments.length, 1);
});

test('coalesceNextQueuedBatch keeps drafts for different pin scopes isolated', () => {
  const items: QueuedMessage[] = [
    msg({ id: 'q1', text: 'polish header', pinId: null }),
    msg({ id: 'q2', text: 'tighten pin card', pinId: 'pin-42' }),
    msg({ id: 'q3', text: 'and brighten title', pinId: null }),
  ];

  const first = coalesceNextQueuedBatch(items, 'proj-1');
  assert.ok(first);
  assert.deepEqual(
    first.matched.map((m) => m.id),
    ['q1', 'q3'],
  );
  assert.deepEqual(
    first.remaining.map((m) => m.id),
    ['q2'],
  );
  assert.equal(first.pinId, null);

  const second = coalesceNextQueuedBatch(first.remaining, 'proj-1');
  assert.ok(second);
  assert.equal(second.pinId, 'pin-42');
  assert.equal(second.combinedText, 'tighten pin card');
});
