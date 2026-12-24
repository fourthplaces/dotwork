import assert from 'node:assert/strict';
import { describe, it } from 'node:test';

import {
  createLiveBarCoreState,
  reduceLiveBarCore,
  shouldAcceptLiveBarManifest,
} from '../src/liveBarState.ts';

describe('LiveBar pure state core (Phase 7 / Gate B13 & Revoke)', () => {
  it('enforces scoped (authorityInstanceId, sessionIncarnation, refName) monotonic manifest ordering', () => {
    const f1 = {
      authorityInstanceId: 'auth-1',
      sessionIncarnation: 1,
      refName: 'take/live-bar/default',
      manifestVersion: 3,
      projectionGen: 1,
    };
    assert.equal(
      shouldAcceptLiveBarManifest(f1, { ...f1, manifestVersion: 2 }),
      false,
      'stale manifestVersion must be rejected',
    );
    assert.equal(
      shouldAcceptLiveBarManifest(f1, { ...f1, manifestVersion: 3, projectionGen: 0 }),
      false,
      'stale projectionGen at same manifestVersion must be rejected',
    );
    assert.equal(
      shouldAcceptLiveBarManifest(f1, { ...f1, manifestVersion: 3, projectionGen: 2 }),
      true,
      'higher projectionGen at same manifestVersion must be accepted',
    );
    assert.equal(
      shouldAcceptLiveBarManifest(f1, { ...f1, authorityInstanceId: 'auth-2', manifestVersion: 1 }),
      true,
      'daemon restart (new authorityInstanceId) resets version fence',
    );
  });

  it('permanently honors revoke and clears flight CSS in disk mode', () => {
    let st = createLiveBarCoreState();
    st = reduceLiveBarCore(st, { type: 'set_flight_css', treeSha: 'tree-1' });
    assert.equal(st.flightCssTreeSha, 'tree-1');
    st = reduceLiveBarCore(st, { type: 'set_compare_mode', mode: 'disk' });
    assert.equal(st.flightCssTreeSha, null);

    st = reduceLiveBarCore(st, { type: 'advance_cursor', cursor: 'cur-1' });
    assert.equal(st.liveManifestCursor, 'cur-1');
    st = reduceLiveBarCore(st, { type: 'revoke' });
    assert.equal(st.revoked, true);
    st = reduceLiveBarCore(st, { type: 'advance_cursor', cursor: 'cur-2' });
    assert.equal(st.liveManifestCursor, 'cur-1', 'revoked state ignores subsequent cursor advances');
    st = reduceLiveBarCore(st, {
      type: 'accept_manifest',
      fence: {
        authorityInstanceId: 'auth-2',
        sessionIncarnation: 2,
        refName: 'take/live-bar/default',
        manifestVersion: 1,
      },
    });
    assert.equal(st.revoked, true, 'revoke must remain permanent even after accept_manifest');
    st = reduceLiveBarCore(st, { type: 'reset_session' });
    assert.equal(st.revoked, false, 'switching to a new session resets revoked state cleanly');
    assert.equal(st.liveManifestCursor, '');
  });
});
