import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import test from 'node:test';
import { DotworkSessionClient } from '../src/session/client.ts';
import { WorkspaceChannelClient } from '../src/session/channelClient.ts';
import type {
  BlobRef,
  MessageBlock,
  ParticipantFeatures,
  PromptKind,
  SurfaceFeatures,
} from '../src/session/types.ts';

class FakeWebSocket {
  static OPEN = 1;
  readyState = 1;
  readonly sent: Array<Record<string, unknown>> = [];
  onopen: (() => void) | null = null;
  onmessage: ((ev: { data: string }) => void) | null = null;
  onclose: (() => void) | null = null;
  onerror: (() => void) | null = null;

  constructor(public readonly url: string) {
    queueMicrotask(() => this.onopen?.());
  }

  send(raw: string): void {
    this.sent.push(JSON.parse(raw) as Record<string, unknown>);
  }

  emitServer(frame: Record<string, unknown>): void {
    this.onmessage?.({ data: JSON.stringify(frame) });
  }

  close(): void {
    this.readyState = 3;
    this.onclose?.();
  }
}

test('Rust <-> TypeScript WorkspaceChannel wire contract stays 1:1 in sync', () => {
  const contractPath = path.resolve(
    import.meta.dirname,
    '../../rust/dotwork-server/tests/channel_protocol_contract.json',
  );
  const contract = JSON.parse(fs.readFileSync(contractPath, 'utf8')) as {
    protocolVersion: number;
    surfaceFeatures: SurfaceFeatures;
    participantFeaturesKeys: string[];
    messageBlockDiscriminants: string[];
    promptKinds: PromptKind[];
    blobRefKeys: string[];
  };

  assert.equal(contract.protocolVersion, 1);

  // Verify TS ParticipantFeatures defaults cover the exact Rust key set
  const defaultFeatures: Required<ParticipantFeatures> = {
    canEdit: true,
    canStreamSteps: false,
    canHandleCancel: true,
    canRenderCapture: true,
    canProposeOptions: false,
    canAskPrompts: false,
    canInterpretDoodles: false,
    ...WorkspaceChannelClient.defaultStudioParticipantFeatures(),
  };
  assert.deepEqual(Object.keys(defaultFeatures).sort(), contract.participantFeaturesKeys);

  // Verify TS BlobRef keys match Rust BlobRef
  const sampleBlob: BlobRef = {
    sha256: 'a'.repeat(64),
    mediaType: 'image/png',
    name: 'doodle.png',
    size: 42,
  };
  assert.deepEqual(Object.keys(sampleBlob).sort(), contract.blobRefKeys);

  // Verify all 5 MessageBlock discriminants exist in TS union
  const sampleBlocks: MessageBlock[] = [
    { type: 'attachment', blob: sampleBlob },
    { type: 'doodle', doodleId: 'd1', strokes: [], blob: sampleBlob },
    { type: 'prompt', promptId: 'p1', kind: 'singleSelect', question: 'Q?' },
    { type: 'gallery', galleryId: 'g1', items: [] },
    { type: 'filmstrip', frames: [sampleBlob] },
  ];
  assert.deepEqual(
    sampleBlocks.map((b) => b.type).sort(),
    contract.messageBlockDiscriminants,
  );
});

test('DotworkSessionClient.bindChannel multiplexes events + live capture over ONE /channel socket and preserves blob auth token', async () => {
  const sockets: FakeWebSocket[] = [];
  class TrackingSocket extends FakeWebSocket {
    constructor(url: string) {
      super(url);
      sockets.push(this);
    }
  }

  const ch = new WorkspaceChannelClient({
    url: 'ws://127.0.0.1:18651/api/dotwork/workspaces/ws-1/channel?token=tok-99',
    workspaceId: 'ws-1',
    name: 'Designer',
    WebSocketImpl: TrackingSocket as unknown as typeof WebSocket,
  });

  // Bearer token forwarded onto blobUrl for <img> tags!
  assert.equal(
    ch.blobUrl('abc123'),
    'http://127.0.0.1:18651/api/dotwork/workspaces/ws-1/blobs/abc123?token=tok-99',
  );

  const client = new DotworkSessionClient({
    endpoint: 'http://127.0.0.1:18651/api/dotwork/sessions/ws-1',
  });
  const unbind = client.bindChannel(ch);

  const receivedEvents: string[] = [];
  const disconnect = client.connectLiveSocket({
    onEvent: (ev) => {
      if (ev.eventType) receivedEvents.push(ev.eventType);
    },
    onCaptureRequest: async ({ reportProgress }) => {
      reportProgress(1, 1);
      return [{ label: 'snap', pngBase64: 'iVBORw0KGgo=' }];
    },
  });

  ch.connect();
  await Promise.resolve();

  // Strictly ONE WebSocket opened (zero duplicate /ws socket)!
  assert.equal(sockets.length, 1);
  const ws = sockets[0]!;
  assert.equal(ws.sent[0]?.type, 'hello');
  assert.equal(
    (ws.sent[0]?.profile as { features?: { canRenderCapture?: boolean } })?.features?.canRenderCapture,
    true,
  );

  // Durable event arrives through bound channel -> reaches onEvent!
  ws.emitServer({
    type: 'feed',
    lane: 'durable',
    topic: 'docs',
    seq: 7,
    eventType: 'pc_updated',
    rev: 2,
    payload: { file: 'app.pc' },
  });
  assert.deepEqual(receivedEvents, ['pc_updated']);

  // Live capture_request arrives over /channel -> sends capture_progress + capture_response back!
  ws.emitServer({
    type: 'capture_request',
    requestId: 'cap-42',
    plan: { kind: 'snapshot' },
  });
  await new Promise((r) => setTimeout(r, 10));
  const capProg = ws.sent.find((f) => f.type === 'capture_progress');
  const capResp = ws.sent.find((f) => f.type === 'capture_response');
  assert.ok(capProg, 'capture_progress sent over single /channel socket');
  assert.equal(capResp?.requestId, 'cap-42');
  assert.equal((capResp?.frames as Array<{ label: string }>)?.[0]?.label, 'snap');

  disconnect();
  unbind();
  ch.dispose();
});
