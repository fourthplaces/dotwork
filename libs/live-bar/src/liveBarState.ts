/**
 * Pure zero-dependency LiveBar state core (Organ 8, Contract 5.3).
 *
 * Keeps minified bundle delta well under the 40,000 UTF-8 byte gate while enforcing:
 * - Scoped `(authorityInstanceId, sessionIncarnation, refName)` monotonic manifest version fencing (Gate B13)
 * - Permanent revoke handling (preventing reconnect storms after `revoke` / `session_closed`)
 * - Tree-matched flight-CSS gating (Gate G20)
 */

export interface LiveBarManifestFence {
  authorityInstanceId?: string;
  sessionIncarnation?: number | string;
  manifestVersion?: number;
  projectionGen?: number;
  refName?: string;
}

export interface LiveBarCoreState {
  compareMode: 'draft' | 'disk';
  liveManifestCursor: string;
  revoked: boolean;
  lastManifestFence: LiveBarManifestFence | null;
  flightCssTreeSha: string | null;
}

export type LiveBarCoreAction =
  | { type: 'set_compare_mode'; mode: 'draft' | 'disk' }
  | { type: 'advance_cursor'; cursor: string }
  | { type: 'reset_cursor' }
  | { type: 'reset_session' }
  | { type: 'revoke' }
  | { type: 'accept_manifest'; fence: LiveBarManifestFence }
  | { type: 'set_flight_css'; treeSha: string }
  | { type: 'drop_flight_css' };

export function createLiveBarCoreState(): LiveBarCoreState {
  return {
    compareMode: 'draft',
    liveManifestCursor: '',
    revoked: false,
    lastManifestFence: null,
    flightCssTreeSha: null,
  };
}

/**
 * Returns true iff `incoming` is newer than or equal to `current` within the same
 * `(authorityInstanceId, sessionIncarnation, refName)` domain, or starts a new domain/boot.
 */
export function shouldAcceptLiveBarManifest(
  current: LiveBarManifestFence | null,
  incoming: LiveBarManifestFence | null | undefined,
): boolean {
  if (!incoming || !current) return true;
  if (
    typeof incoming.authorityInstanceId !== 'string' ||
    typeof current.authorityInstanceId !== 'string' ||
    typeof incoming.manifestVersion !== 'number' ||
    typeof current.manifestVersion !== 'number'
  ) {
    return true;
  }
  if (
    incoming.authorityInstanceId !== current.authorityInstanceId ||
    String(incoming.sessionIncarnation ?? '') !== String(current.sessionIncarnation ?? '') ||
    (incoming.refName ?? '') !== (current.refName ?? '')
  ) {
    return true;
  }
  if (incoming.manifestVersion > current.manifestVersion) return true;
  if (incoming.manifestVersion < current.manifestVersion) return false;
  return (incoming.projectionGen ?? 0) >= (current.projectionGen ?? 0);
}

export function reduceLiveBarCore(
  state: LiveBarCoreState,
  action: LiveBarCoreAction,
): LiveBarCoreState {
  switch (action.type) {
    case 'set_compare_mode':
      return {
        ...state,
        compareMode: action.mode,
        flightCssTreeSha: action.mode === 'disk' ? null : state.flightCssTreeSha,
      };
    case 'advance_cursor':
      if (!action.cursor || state.revoked) return state;
      return { ...state, liveManifestCursor: action.cursor };
    case 'reset_cursor':
      return { ...state, liveManifestCursor: '' };
    case 'reset_session':
      return {
        ...state,
        liveManifestCursor: '',
        revoked: false,
        lastManifestFence: null,
        flightCssTreeSha: null,
      };
    case 'revoke':
      return { ...state, revoked: true, flightCssTreeSha: null };
    case 'accept_manifest':
      if (state.revoked) return state;
      if (!shouldAcceptLiveBarManifest(state.lastManifestFence, action.fence)) {
        return state;
      }
      return {
        ...state,
        lastManifestFence: action.fence,
      };
    case 'set_flight_css':
      if (state.compareMode === 'disk' || state.revoked) return state;
      return { ...state, flightCssTreeSha: action.treeSha };
    case 'drop_flight_css':
      return { ...state, flightCssTreeSha: null };
  }
}
