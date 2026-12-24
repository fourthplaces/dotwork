import assert from 'node:assert/strict';
import { describe, it } from 'node:test';

import { liveSignalTopicsForEvent } from '../src/session/client.ts';
import { createLosslessStagingProjector } from '../src/session/stagingProjector.ts';
import type { StagingSet, VariationProposal } from '../src/session/types.ts';

describe('Lossless Studio Staging Compatibility Projector (Phase 6 / Contract 4.3)', () => {
  it('preserves full authorized public patch payloads and strips any private proposals', () => {
    const projector = createLosslessStagingProjector();
    const publicProposal: VariationProposal = {
      id: 'var-public',
      label: 'Warm Daylight',
      patch: { setParams: { 'style.accent': '#f97316', 'style.radius': 12 } },
      codeWrites: { 'theme.ts': 'export const accent = "#f97316";' },
      private: false,
    };
    const privateProposal: VariationProposal = {
      id: 'var-secret',
      label: 'SECRET_PRIVATE_LABEL',
      patch: { setParams: { 'style.accent': '#000000' } },
      private: true,
    };

    const action = projector.project(
      {
        seq: 1,
        rev: 3,
        eventType: 'staging_updated',
        payload: {
          staging: {
            proposals: [publicProposal, privateProposal],
            previewingId: 'var-secret',
          },
        },
      },
      { proposals: [], previewingId: null },
    );

    assert.equal(action.kind, 'replace');
    assert.equal(action.staging.proposals.length, 1);
    assert.equal(action.staging.proposals[0]?.id, 'var-public');
    assert.deepEqual(action.staging.proposals[0]?.patch, publicProposal.patch);
    assert.deepEqual(action.staging.proposals[0]?.codeWrites, publicProposal.codeWrites);
    assert.equal(action.staging.previewingId, null);
  });

  it('applies replacement public snapshot on public -> private transition without wiping sibling public proposals (Gate G11)', () => {
    const projector = createLosslessStagingProjector();
    const propA: VariationProposal = {
      id: 'pub-a',
      label: 'Option A',
      patch: { setParams: { 'style.bg': '#ffffff' } },
    };
    const propB: VariationProposal = {
      id: 'pub-b',
      label: 'Option B',
      patch: { setParams: { 'style.bg': '#111827' } },
    };
    const current: StagingSet = {
      proposals: [propA, propB],
      previewingId: 'pub-a',
    };

    // `pub-a` transitions public -> private: server emits replacement public snapshot containing ONLY `pub-b`.
    const action = projector.project(
      {
        seq: 2,
        rev: 4,
        eventType: 'staging_updated',
        payload: {
          staging: {
            proposals: [propB],
            previewingId: null,
          },
        },
      },
      current,
    );

    assert.equal(action.kind, 'replace');
    assert.equal(action.restoreBaseline, true, 'must restore baseline because previewed pub-a disappeared');
    assert.equal(action.staging.proposals.length, 1, 'sibling public proposal pub-b must NOT be discarded');
    assert.equal(action.staging.proposals[0]?.id, 'pub-b');
    assert.deepEqual(action.staging.proposals[0]?.patch, propB.patch);
  });

  it('deduplicates canonical staging.* and legacy command_applied variations.* deliveries', () => {
    const projector = createLosslessStagingProjector();
    const prop: VariationProposal = {
      id: 'var-1',
      label: 'Editorial Serif',
      patch: { setParams: { 'style.font': 'Instrument Serif' } },
    };

    const canonical = projector.project(
      {
        seq: 10,
        rev: 5,
        eventType: 'staging.proposed',
        payload: { proposals: [prop] },
      },
      { proposals: [], previewingId: null },
    );
    assert.equal(canonical.kind, 'replace');

    // Legacy mirror for the same rev & identical proposal set must be deduplicated to noop!
    const legacyDup = projector.project(
      {
        seq: 11,
        rev: 5,
        eventType: 'command_applied',
        payload: { command: 'variations.propose', params: { variations: [prop] } },
      },
      { proposals: [prop], previewingId: null },
    );
    assert.equal(legacyDup.kind, 'noop');

    // Canonical staging.* topics route to ['staging'] in liveSignalTopicsForEvent.
    assert.deepEqual(liveSignalTopicsForEvent('staging.updated'), ['staging']);
    assert.deepEqual(liveSignalTopicsForEvent('staging.proposed'), ['staging']);
    assert.deepEqual(liveSignalTopicsForEvent('staging.previewed'), ['staging']);
    assert.deepEqual(liveSignalTopicsForEvent('staging.applied'), ['staging']);
    assert.deepEqual(liveSignalTopicsForEvent('staging.discarded'), ['staging']);
  });

  it('clears previewingId to null when legacy variations.preview references an unknown or unauthorized id', () => {
    const projector = createLosslessStagingProjector();
    const prop: VariationProposal = {
      id: 'pub-1',
      label: 'Public A',
      patch: { setParams: { 'style.bg': '#fff' } },
    };
    const action = projector.project(
      {
        seq: 20,
        rev: 6,
        eventType: 'command_applied',
        payload: { command: 'variations.preview', params: { variationId: 'private-secret-id' } },
      },
      { proposals: [prop], previewingId: 'pub-1' },
    );
    assert.equal(action.kind, 'preview');
    assert.equal(action.previewingId, null);
    assert.equal(action.restoreBaseline, true);
  });
});
