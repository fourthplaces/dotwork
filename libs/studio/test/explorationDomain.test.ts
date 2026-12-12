import assert from 'node:assert/strict';
import test from 'node:test';

import type { EngineOffer, ExplorationCandidate, ExplorationEventEnvelope } from '@dotwork/stage-protocol';
import {
  initialExplorationUiState,
  reduceExplorationUiState,
  selectActiveChatControls,
  selectActiveCheckpointOffers,
  selectBuildStartRequest,
  selectCandidateHasPendingUpgrade,
  selectFocusedCandidate,
} from '../src/domains/exploration/index.ts';
import { DotworkSessionClient } from '../src/session/client.ts';

const REMOTE_3D_OFFER: EngineOffer = {
  targetId: 'custom/doodle-3d',
  executorVersion: 'doodle-3d-v1',
  label: 'Doodle to 3D',
  acceptedInputs: ['doodle', 'motion_arrows', 'text'],
  outputProfiles: ['model.glb.v1'],
  count: { default: 3, min: 1, max: 6 },
  steering: {
    supportsDrift: true,
    supportsReferencePull: true,
    supportsSelectionScope: false,
    supportsMultiParentBlend: false,
  },
  controls: [
    {
      id: 'turntableSpeed',
      label: 'Turntable speed',
      kind: 'slider',
      effect: 'live',
      liveBinding: 'spin',
      defaultValue: 0.6,
      min: 0,
      max: 2,
      step: 0.1,
    },
    {
      id: 'materialFinish',
      label: 'Material',
      kind: 'pills',
      effect: 'reroll',
      defaultValue: 'clay',
      options: [
        { value: 'clay', label: 'Matte Clay' },
        { value: 'celadon', label: 'Celadon Glaze' },
      ],
    },
  ],
  availability: 'available',
};

function makeCandidate(id: string, revision: number, readiness: 'preview' | 'ready'): ExplorationCandidate {
  return {
    id,
    revision,
    targetId: 'custom/doodle-3d',
    label: `1 · Clay Teapot r${revision}`,
    readiness,
    artifacts: [
      {
        digest: `sha-${id}-r${revision}`,
        mediaType: 'model/gltf-binary',
        byteLength: 4096,
        role: 'playable',
        format: 'model.glb.v1',
        formatVersion: 1,
      },
    ],
    checkpoints: [
      {
        ref: `ckpt:3d:${id}-r${revision}`,
        label: 'Keep 3D form',
        description: 'Freeze mesh geometry and vary glaze & lighting',
      },
    ],
    continuation: `cont:${id}:r${revision}`,
  };
}

test('exploration domain handles any unfamiliar engine generically with live vs reroll Chat knobs, zero rug-pull upgrades, generation fencing, and opaque locks', () => {
  let s = reduceExplorationUiState(initialExplorationUiState, {
    type: 'exploration/described',
    offers: [REMOTE_3D_OFFER],
    activeTarget: 'custom/doodle-3d',
  });

  // 1. Engine-raised knobs partition cleanly into live (60fps) vs reroll (next exploration.start)
  // and remain WeakMap-memoized (referentially identical across React renders for same state ref).
  const knobs = selectActiveChatControls(s);
  assert.strictEqual(selectActiveChatControls(s), knobs);
  assert.deepEqual(
    knobs.live.map((c) => c.id),
    ['turntableSpeed'],
  );
  assert.deepEqual(
    knobs.reroll.map((c) => c.id),
    ['materialFinish'],
  );
  assert.equal(s.controlValues.materialFinish, 'clay');

  // 2. Start Roll #1 (generation 1)
  s = reduceExplorationUiState(s, {
    type: 'exploration/started',
    ack: {
      protocolVersion: 1,
      explorationId: 'exp-1',
      runId: 'run-1',
      generation: 1,
      targetId: 'custom/doodle-3d',
      intent: 'generate',
      fidelity: 'preview',
      slots: [
        { slot: 0, attempt: 1, status: 'queued' },
        { slot: 1, attempt: 1, status: 'queued' },
      ],
      baseEpoch: 1,
      baseRev: 1,
      baseTreeSha256: 'abc',
      idempotentReplay: false,
    },
  });

  const envR1: ExplorationEventEnvelope = {
    protocolVersion: 1,
    explorationId: 'exp-1',
    runId: 'run-1',
    generation: 1,
    sequence: 1,
    slot: 0,
    attempt: 1,
    candidateId: 'cand-a',
    candidateRevision: 1,
    event: { type: 'candidate', slot: 0, candidate: makeCandidate('cand-a', 1, 'preview') },
  };
  s = reduceExplorationUiState(s, { type: 'exploration/envelopeReceived', envelope: envR1 });
  s = reduceExplorationUiState(s, { type: 'exploration/candidateFocused', candidateId: 'cand-a' });
  assert.equal(selectFocusedCandidate(s)?.revision, 1);
  assert.equal(selectCandidateHasPendingUpgrade(s, 'cand-a'), false);

  // 3. Background `continue` emits richer r2 -> displayedRevision MUST STAY PINNED AT r1 (ZERO RUG-PULL!)
  const envR2: ExplorationEventEnvelope = {
    protocolVersion: 1,
    explorationId: 'exp-1',
    runId: 'run-2',
    generation: 2,
    sequence: 2,
    slot: 0,
    attempt: 1,
    candidateId: 'cand-a',
    candidateRevision: 2,
    event: { type: 'candidate', slot: 0, candidate: makeCandidate('cand-a', 2, 'ready') },
  };
  s = reduceExplorationUiState(s, { type: 'exploration/envelopeReceived', envelope: envR2 });
  assert.equal(selectFocusedCandidate(s)?.revision, 1, 'Displayed revision must never rug-pull!');
  assert.equal(selectCandidateHasPendingUpgrade(s, 'cand-a'), true);

  // Explicit user switch adopts r2 cleanly
  s = reduceExplorationUiState(s, {
    type: 'exploration/displayedRevisionSelected',
    candidateId: 'cand-a',
    revision: 2,
  });
  assert.equal(selectFocusedCandidate(s)?.revision, 2);
  assert.equal(selectCandidateHasPendingUpgrade(s, 'cand-a'), false);

  // 4. Opaque checkpoint lock + reroll knob feeds straight into next StartExplorationRequest
  const offers = selectActiveCheckpointOffers(s);
  assert.equal(offers[0]?.label, 'Keep 3D form');
  s = reduceExplorationUiState(s, {
    type: 'exploration/checkpointLockSelected',
    checkpointRef: offers[0]!.ref,
  });
  s = reduceExplorationUiState(s, {
    type: 'exploration/controlChanged',
    controlId: 'materialFinish',
    value: 'celadon',
  });
  s = reduceExplorationUiState(s, {
    type: 'exploration/controlChanged',
    controlId: 'turntableSpeed',
    value: 1.4,
  });

  const nextReq = selectBuildStartRequest(s, {
    instruction: 'Glossy glaze study',
    interpretationOverride: 'Celadon ceramic teapot on bamboo stand',
    clarifierAnswers: { lighting: 'north-window' },
    slotTargets: ['custom/doodle-3d', 'dotwork/brushwork'],
  });
  assert.ok(nextReq);
  assert.equal(nextReq.targetId, 'custom/doodle-3d');
  assert.equal(nextReq.steering?.lockCheckpoint, 'ckpt:3d:cand-a-r2');
  assert.deepEqual(nextReq.controls, { materialFinish: 'celadon' });
  assert.equal(nextReq.interpretationOverride, 'Celadon ceramic teapot on bamboo stand');
  assert.deepEqual(nextReq.clarifierAnswers, { lighting: 'north-window' });
  assert.deepEqual(nextReq.slotTargets, ['custom/doodle-3d', 'dotwork/brushwork']);

  // 5. Generation fencing: Roll #3 starts (gen 3); stale gen 1 failure CANNOT clobber active slots
  s = reduceExplorationUiState(s, {
    type: 'exploration/started',
    ack: {
      protocolVersion: 1,
      explorationId: 'exp-1',
      runId: 'run-3',
      generation: 3,
      targetId: 'custom/doodle-3d',
      intent: 'generate',
      fidelity: 'preview',
      slots: [{ slot: 0, attempt: 1, status: 'queued' }],
      baseEpoch: 1,
      baseRev: 1,
      baseTreeSha256: 'abc',
      idempotentReplay: false,
    },
  });
  s = reduceExplorationUiState(s, {
    type: 'exploration/envelopeReceived',
    envelope: {
      protocolVersion: 1,
      explorationId: 'exp-1',
      runId: 'run-1',
      generation: 1,
      sequence: 9,
      slot: 0,
      attempt: 1,
      event: { type: 'failed', slot: 0, code: 'stale', message: 'late timeout', retryable: true },
    },
  });
  assert.equal(s.slots[0]?.status, 'queued');
});

test('DotworkSessionClient exploration CAS prefetch cache coalesces concurrent fetches and serves instant O(1) hits', async () => {
  let fetchCount = 0;
  const payload = new Uint8Array([1, 2, 3, 4, 5]);
  const fakeFetch: typeof fetch = (async () => {
    fetchCount += 1;
    await new Promise((r) => setTimeout(r, 10));
    return new Response(payload, { status: 200 });
  }) as unknown as typeof fetch;

  const client = new DotworkSessionClient({
    endpoint: 'http://127.0.0.1:8651/api/dotwork/sessions/ws-1',
    fetchImpl: fakeFetch,
  });

  // Concurrent requests for the same immutable digest coalesce to ONE HTTP fetch!
  const [a, b] = await Promise.all([
    client.fetchExplorationArtifactBytes('sha256:demo'),
    client.fetchExplorationArtifactBytes('sha256:demo'),
  ]);
  assert.equal(fetchCount, 1);
  assert.deepEqual(a, payload);
  assert.deepEqual(b, payload);

  // Subsequent lookup is instantaneous O(1) from cache with zero network calls!
  const cached = client.getCachedExplorationArtifact('sha256:demo');
  assert.deepEqual(cached, payload);
  const c = await client.fetchExplorationArtifactBytes('sha256:demo');
  assert.equal(fetchCount, 1);
  assert.deepEqual(c, payload);
});
