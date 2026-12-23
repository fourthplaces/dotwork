import assert from 'node:assert/strict';
import test from 'node:test';
import { toLiveHitTarget, type LiveDomHit } from '../src/domTarget.ts';
import {
  commitLiveDraftSave,
  discardLiveDraft,
  prepareLiveDraftSave,
  toggleCompareMode,
  type FetchLike,
} from '../src/draftActions.ts';

test('toLiveHitTarget preserves Paperclip provenance and engine sub-layer identity', () => {
  const hit: LiveDomHit = {
    element: {} as Element,
    rect: { x: 10, y: 20, width: 140, height: 40 },
    label: 'PrimaryButton',
    badge: 'button.pc · PrimaryButton',
    isPaperclip: true,
    pcId: 'button.pc#root',
    instId: 'page.pc#cta_1',
    layerId: 'stroke_sky',
    layerLabel: 'Sky Wash',
    engineKind: 'dotwork/brushwork',
    file: 'button.pc',
    nodeId: 'root',
    componentName: 'PrimaryButton',
    tagName: 'button',
    visibleInstances: 2,
    repoReuseCount: 3,
    breadcrumbs: [],
  };

  const target = toLiveHitTarget(hit);
  assert.equal(target.pcId, 'button.pc#root');
  assert.equal(target.instId, 'page.pc#cta_1');
  assert.equal(target.layerId, 'stroke_sky');
  assert.equal(target.layerLabel, 'Sky Wash');
  assert.equal(target.engineKind, 'dotwork/brushwork');
  assert.equal(target.fallback, undefined);
});

test('toLiveHitTarget populates fallback metadata when host DOM element has no pcId', () => {
  const hit: LiveDomHit = {
    element: {} as Element,
    rect: { x: 0, y: 0, width: 80, height: 32 },
    label: 'Submit',
    badge: 'src/Form.tsx:12 · button',
    isPaperclip: false,
    srcHint: 'src/Form.tsx:12',
    tagName: 'button',
    textPreview: 'Submit',
    visibleInstances: 1,
    repoReuseCount: 1,
    breadcrumbs: [],
  };

  const target = toLiveHitTarget(hit);
  assert.equal(target.pcId, undefined);
  assert.deepEqual(target.fallback, {
    label: 'Submit',
    src: 'src/Form.tsx:12',
    tagName: 'button',
    textPreview: 'Submit',
  });
});

test('discardLiveDraft fails closed on HTTP 502 instead of reporting fake revert success', async () => {
  const mockFetch: FetchLike = async () => ({
    ok: false,
    status: 502,
    async json() {
      return { error: 'Dotwork daemon unreachable' };
    },
  });
  const res = await discardLiveDraft(mockFetch, 's1', 'take/live-bar/default');
  assert.equal(res.ok, false);
  assert.match(res.error ?? '', /daemon unreachable/i);
});

test('toggleCompareMode fails closed on HTTP 502 or ok:false so UI rolls back compareMode', async () => {
  const mock502: FetchLike = async () => ({
    ok: false,
    status: 502,
    async json() {
      return { error: 'Proxy error' };
    },
  });
  const res = await toggleCompareMode(mock502, 'disk');
  assert.equal(res.ok, false);
  assert.match(res.error ?? '', /Proxy error/);
});

test('prepareLiveDraftSave routes to /draft/prepare and distinguishes clean auto-pass vs requireReview', async () => {
  const seenRequests: Array<{ url: string; body?: string }> = [];
  const cleanFetch: FetchLike = async (url, init) => {
    seenRequests.push({ url, body: init?.body });
    return {
      ok: true,
      status: 200,
      async json() {
        return {
          refName: 'take/live-bar/default',
          beatId: 'b-10',
          draftTreeSha256: 'sha256_clean_b10',
          mainTreeSha256: 'sha256_main_1',
          compatibility: 'clean',
          changedPaths: ['pc/button.pc'],
          affectedComponentCount: 1,
          gateVerdict: { status: 'autoPass' },
          impactGallery: [],
        };
      },
    };
  };
  const clean = await prepareLiveDraftSave(cleanFetch, 's1', 'take/live-bar/default', {
    file: 'button.pc',
    nodeId: 'root',
    componentName: 'HeroButton',
  });
  assert.equal(clean.ok, true);
  assert.equal(clean.needsReview, false);
  assert.equal(seenRequests[0].url, '/__dotwork/api/sessions/s1/draft/prepare');
  assert.deepEqual(JSON.parse(seenRequests[0].body ?? '{}').requestedScope, {
    kind: 'instanceOnly',
    file: 'button.pc',
    componentName: 'HeroButton',
  });

  const reviewFetch: FetchLike = async () => ({
    ok: true,
    status: 200,
    async json() {
      return {
        refName: 'take/live-bar/default',
        beatId: 'b-11',
        draftTreeSha256: 'sha256_review_b11',
        mainTreeSha256: 'sha256_main_1',
        compatibility: 'clean',
        changedPaths: ['pc/tokens.pc'],
        affectedComponentCount: 4,
        gateVerdict: {
          status: 'requireReview',
          surpriseReason: 'Touches shared accent token used by 4 components.',
          touchedSharedTokens: ['accent'],
        },
        impactGallery: [
          {
            componentName: 'HeroButton',
            file: 'pc/button.pc',
            reasons: ['Uses token accent'],
          },
        ],
      };
    },
  });
  const review = await prepareLiveDraftSave(reviewFetch, 's1', 'take/live-bar/default', {
    file: 'button.pc',
    nodeId: 'root',
  });
  assert.equal(review.ok, true);
  assert.equal(review.needsReview, true);
  assert.equal(review.payload?.gateVerdict?.status, 'requireReview');

  // Empty gallery + requireReview MUST STILL require review (never auto-approve!)
  const emptyGalleryReview = await prepareLiveDraftSave(
    async () => ({
      ok: true,
      status: 200,
      async json() {
        return {
          refName: 'take/live-bar/default',
          beatId: 'b-12',
          draftTreeSha256: 'sha256_empty_b12',
          mainTreeSha256: 'sha256_main_1',
          compatibility: 'clean',
          changedPaths: ['pc/tokens.pc'],
          gateVerdict: { status: 'requireReview', surpriseReason: 'Shared token modified.' },
          impactGallery: [],
        };
      },
    }),
    's1',
    'take/live-bar/default',
  );
  assert.equal(emptyGalleryReview.ok, true);
  assert.equal(emptyGalleryReview.needsReview, true);

  // Missing/malformed gateVerdict OR missing beatId MUST fail closed instead of auto-approving!
  const malformed = await prepareLiveDraftSave(
    async () => ({
      ok: true,
      status: 200,
      async json() {
        return { beatId: 'b-13', compatibility: 'clean', changedPaths: ['pc/button.pc'] };
      },
    }),
    's1',
    'take/live-bar/default',
  );
  assert.equal(malformed.ok, false);
  assert.equal(malformed.needsReview, false);

  const missingBeat = await prepareLiveDraftSave(
    async () => ({
      ok: true,
      status: 200,
      async json() {
        return {
          refName: 'take/live-bar/default',
          draftTreeSha256: 'sha256_no_beat',
          mainTreeSha256: 'sha256_main_1',
          compatibility: 'clean',
          gateVerdict: { status: 'autoPass' },
        };
      },
    }),
    's1',
    'take/live-bar/default',
  );
  assert.equal(missingBeat.ok, false);
  assert.match(missingBeat.error ?? '', /beatId/i);

  // Missing `draftTreeSha256` or `mainTreeSha256` MUST fail closed independently!
  const missingTreeSha = await prepareLiveDraftSave(
    async () => ({
      ok: true,
      status: 200,
      async json() {
        return {
          refName: 'take/live-bar/default',
          beatId: 'b-14',
          mainTreeSha256: 'sha256_main_1',
          compatibility: 'clean',
          gateVerdict: { status: 'autoPass' },
        };
      },
    }),
    's1',
    'take/live-bar/default',
  );
  assert.equal(missingTreeSha.ok, false);
  assert.match(missingTreeSha.error ?? '', /draftTreeSha256/i);

  const missingMainTreeSha = await prepareLiveDraftSave(
    async () => ({
      ok: true,
      status: 200,
      async json() {
        return {
          refName: 'take/live-bar/default',
          beatId: 'b-14',
          draftTreeSha256: 'sha256_draft_1',
          compatibility: 'clean',
          gateVerdict: { status: 'autoPass' },
        };
      },
    }),
    's1',
    'take/live-bar/default',
  );
  assert.equal(missingMainTreeSha.ok, false);
  assert.match(missingMainTreeSha.error ?? '', /mainTreeSha256/i);

  // `prepareLiveDraftSave` forwards explicit strategy (detach/fork/upstream) for re-prepare!
  let capturedPrepareBody: Record<string, unknown> = {};
  const stratPrep = await prepareLiveDraftSave(
    async (_url, init) => {
      capturedPrepareBody = JSON.parse(init?.body ?? '{}') as Record<string, unknown>;
      return {
        ok: true,
        status: 200,
        async json() {
          return {
            refName: 'take/live-bar/default',
            beatId: 'b-15',
            draftTreeSha256: 'sha256_d15',
            mainTreeSha256: 'sha256_m15',
            compatibility: 'clean',
            gateVerdict: { status: 'autoPass' },
          };
        },
      };
    },
    's1',
    'take/live-bar/default',
    { file: 'button.pc', nodeId: 'root', componentName: 'HeroButton' },
    { kind: 'detach', preserveHeadProps: true },
    'button.pc',
    'root',
  );
  assert.equal(stratPrep.ok, true);
  assert.deepEqual(capturedPrepareBody.strategy, {
    kind: 'detach',
    file: 'button.pc',
    elementId: 'root',
    preserveHeadProps: true,
  });

  // HTTP 200 with malformed JSON MUST fail closed for compare, discard, AND commitSave!
  const badJsonFetch: FetchLike = async () => ({
    ok: true,
    status: 200,
    async json() {
      throw new SyntaxError('Unexpected token <');
    },
  });
  assert.equal((await toggleCompareMode(badJsonFetch, 'disk')).ok, false);
  assert.equal((await discardLiveDraft(badJsonFetch, 's1', 'take/live-bar/default')).ok, false);
  assert.equal(
    (
      await commitLiveDraftSave(badJsonFetch, {
        sessionId: 's1',
        refName: 'take/live-bar/default',
        expectedBeatId: 'b-1',
        expectedTreeSha256: 'sha256_b1',
        expectedMainTreeSha256: 'sha256_main_1',
      })
    ).ok,
    false,
  );

  // HTTP 200 `{}` (missing ok:true / diskWrittenPaths) MUST fail closed instead of inventing 1 file!
  const emptyObjFetch: FetchLike = async () => ({
    ok: true,
    status: 200,
    async json() {
      return {};
    },
  });
  assert.equal(
    (
      await commitLiveDraftSave(emptyObjFetch, {
        sessionId: 's1',
        refName: 'take/live-bar/default',
        expectedBeatId: 'b-1',
        expectedTreeSha256: 'sha256_b1',
        expectedMainTreeSha256: 'sha256_main_1',
      })
    ).ok,
    false,
  );

  // Incomplete `detach` strategy OR missing review identity MUST fail closed BEFORE calling fetch!
  let fetchCalled = false;
  const neverCalledFetch: FetchLike = async () => {
    fetchCalled = true;
    return { ok: true, status: 200, async json() { return { ok: true, diskWrittenPaths: [] }; } };
  };
  const missingReviewIdentity = await commitLiveDraftSave(neverCalledFetch, {
    sessionId: 's1',
    refName: 'take/live-bar/default',
  });
  assert.equal(missingReviewIdentity.ok, false);
  assert.equal(fetchCalled, false);
  const missingMainIdentity = await commitLiveDraftSave(neverCalledFetch, {
    sessionId: 's1',
    refName: 'take/live-bar/default',
    expectedBeatId: 'b-1',
    expectedTreeSha256: 'sha256_b1',
  });
  assert.equal(missingMainIdentity.ok, false);
  assert.equal(fetchCalled, false);
  const incompleteDetach = await commitLiveDraftSave(neverCalledFetch, {
    sessionId: 's1',
    refName: 'take/live-bar/default',
    expectedBeatId: 'b-1',
    expectedTreeSha256: 'sha256_b1',
    expectedMainTreeSha256: 'sha256_main_1',
    strategy: { kind: 'detach', preserveHeadProps: true },
    scopeFile: 'button.pc',
  });
  assert.equal(incompleteDetach.ok, false);
  assert.equal(fetchCalled, false);

  const incompleteScopedUpstream = await commitLiveDraftSave(neverCalledFetch, {
    sessionId: 's1',
    refName: 'take/live-bar/default',
    expectedBeatId: 'b-1',
    expectedTreeSha256: 'sha256_b1',
    expectedMainTreeSha256: 'sha256_main_1',
    strategy: { kind: 'upstream', includeSharedTokens: false },
    scopeFile: 'button.pc',
  });
  assert.equal(incompleteScopedUpstream.ok, false);
  assert.equal(fetchCalled, false);

  // Non-string entries in `diskWrittenPaths` MUST fail closed!
  const nonStringPathsFetch: FetchLike = async () => ({
    ok: true,
    status: 200,
    async json() {
      return { ok: true, diskWrittenPaths: [null, 42] };
    },
  });
  assert.equal(
    (
      await commitLiveDraftSave(nonStringPathsFetch, {
        sessionId: 's1',
        refName: 'take/live-bar/default',
        expectedBeatId: 'b-1',
        expectedTreeSha256: 'sha256_b1',
        expectedMainTreeSha256: 'sha256_main_1',
      })
    ).ok,
    false,
  );

  // `compatibility !== 'clean'` MUST force `needsReview: true` even if `gateVerdict.status === 'autoPass'`!
  const conflictAutoPass = await prepareLiveDraftSave(
    async () => ({
      ok: true,
      status: 200,
      async json() {
        return {
          refName: 'take/live-bar/default',
          beatId: 'b-2',
          draftTreeSha256: 'abc123def456',
          mainTreeSha256: 'sha256_main_2',
          compatibility: 'hasConflicts',
          gateVerdict: { status: 'autoPass' },
        };
      },
    }),
    's1',
    'take/live-bar/default',
  );
  assert.equal(conflictAutoPass.ok, true);
  assert.equal(conflictAutoPass.needsReview, true);

  // `commitLiveDraftSave` forwards `expectedTreeSha256` & `expectedMainTreeSha256` alongside `expectedBeatId`!
  let capturedBody: Record<string, unknown> = {};
  const okCommit = await commitLiveDraftSave(
    async (_url, init) => {
      capturedBody = JSON.parse(init?.body ?? '{}') as Record<string, unknown>;
      return {
        ok: true,
        status: 200,
        async json() {
          return { ok: true, diskWrittenPaths: ['pc/button.pc'] };
        },
      };
    },
    {
      sessionId: 's1',
      refName: 'take/live-bar/default',
      expectedBeatId: 'b-2',
      expectedTreeSha256: 'abc123def456',
      expectedMainTreeSha256: 'sha256_main_2',
    },
  );
  assert.equal(okCommit.ok, true);
  assert.equal(capturedBody.expectedBeatId, 'b-2');
  assert.equal(capturedBody.expectedTreeSha256, 'abc123def456');
  assert.equal(capturedBody.expectedMainTreeSha256, 'sha256_main_2');

  // M19 (P2-5): Wrong refName, missing refName, and malformed `ok: "false"` MUST fail closed!
  const wrongRefPrep = await prepareLiveDraftSave(
    async () => ({
      ok: true,
      status: 200,
      async json() {
        return {
          refName: 'take/other-take',
          beatId: 'b-20',
          draftTreeSha256: 'sha_d20',
          mainTreeSha256: 'sha_m20',
          compatibility: 'clean',
          gateVerdict: { status: 'autoPass' },
        };
      },
    }),
    's1',
    'take/live-bar/default',
  );
  assert.equal(wrongRefPrep.ok, false);

  const malformedOkPrep = await prepareLiveDraftSave(
    async () => ({
      ok: true,
      status: 200,
      async json() {
        return {
          ok: 'false',
          refName: 'take/live-bar/default',
          beatId: 'b-21',
          draftTreeSha256: 'sha_d21',
          mainTreeSha256: 'sha_m21',
          compatibility: 'clean',
          gateVerdict: { status: 'autoPass' },
        };
      },
    }),
    's1',
    'take/live-bar/default',
  );
  assert.equal(malformedOkPrep.ok, false);

  // M21 (P1-9): `discardLiveDraft` forwards `expectedBeatId` & `expectedTreeSha256` guards and
  // fails closed when the server rejects a stale discard!
  let discardBody: Record<string, unknown> = {};
  const guardedDiscard = await discardLiveDraft(
    async (_url, init) => {
      discardBody = JSON.parse(init?.body ?? '{}') as Record<string, unknown>;
      return {
        ok: true,
        status: 200,
        async json() {
          return { ok: true };
        },
      };
    },
    's1',
    'take/live-bar/default',
    { expectedBeatId: 'b-42', expectedTreeSha256: 'sha_draft_42' },
  );
  assert.equal(guardedDiscard.ok, true);
  assert.equal(discardBody.expectedBeatId, 'b-42');
  assert.equal(discardBody.expectedTreeSha256, 'sha_draft_42');

  const staleDiscard = await discardLiveDraft(
    async () => ({
      ok: false,
      status: 400,
      async json() {
        return { error: 'Stale discard rejected: draft moved.' };
      },
    }),
    's1',
    'take/live-bar/default',
    { expectedBeatId: 'b-old', expectedTreeSha256: 'sha_old' },
  );
  assert.equal(staleDiscard.ok, false);
  assert.match(staleDiscard.error ?? '', /Stale discard rejected/);
});
