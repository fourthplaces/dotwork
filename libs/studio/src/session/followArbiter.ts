// Pure client-side FollowArbiter (framework-agnostic; mirrored 1:1 on Web, Desktop & SwiftUI).
// Enforces:
// - Off by default (`Off` | `Auto` | `Peer`)
// - 750ms cross-document dwell (`E1`)
// - 1500ms active-speaker hysteresis preventing 2-agent ping-pong (`E5`)
// - Burst-to-tour folding (`>= 3` targets in 600ms -> user-paced walkthrough)
// - Hard `isUserBusy` suppression (`E4`)
// - Instant frame-0 yield to `paused: true` on any user pan/zoom/drag/Esc

import type { AttentionStop, FollowModeState } from './attentionTypes.ts';

export const DOC_SWITCH_DWELL_MS = 750;
export const SPEAKER_SWITCH_DWELL_MS = 1500;
export const BURST_COALESCE_WINDOW_MS = 600;
export const BURST_TO_TOUR_THRESHOLD = 3;

export type FollowActivitySample = {
  peerId: string;
  document: string | null;
  stop: AttentionStop;
  atMs: number;
};

export type FollowArbiterMemory = {
  pendingDocSwitch: {
    peerId: string;
    document: string;
    stop: AttentionStop;
    firstSeenMs: number;
  } | null;
  recentBurst: Array<{ key: string; stop: AttentionStop; atMs: number }>;
};

export function createFollowArbiterMemory(): FollowArbiterMemory {
  return {
    pendingDocSwitch: null,
    recentBurst: [],
  };
}

export type FollowDecision =
  | { kind: 'ignore' }
  | { kind: 'wait_dwell'; nextMode: FollowModeState; dwellRemainingMs: number }
  | { kind: 'follow_stop'; nextMode: FollowModeState; stop: AttentionStop }
  | { kind: 'open_tour'; nextMode: FollowModeState; stops: AttentionStop[] };

function stopKey(stop: AttentionStop): string {
  const t = stop.target;
  switch (t.kind) {
    case 'node':
      return `node:${t.file ?? ''}:${t.id}:${t.instance ?? 0}`;
    case 'layer':
      return `layer:${t.file ?? ''}:${t.id}`;
    case 'control':
      return `control:${t.id}`;
    case 'region':
      return `region:${t.file ?? ''}:${t.rect.join(',')}`;
    case 'file':
      return `file:${t.file}`;
  }
}

/** Frame-0 yield when the user pans, zooms, selects on canvas, or drags a control. */
export function yieldFollowOnUserInput(mode: FollowModeState): FollowModeState {
  if (mode.kind === 'off' || mode.paused) return mode;
  return { ...mode, paused: true };
}

/** Resume a paused Auto-Follow or Peer-Follow session. */
export function resumeFollow(mode: FollowModeState): FollowModeState {
  if (mode.kind === 'off' || !mode.paused) return mode;
  return { ...mode, paused: false };
}

/** Toggle global Auto-Follow (`Off` <-> `Auto`). */
export function toggleAutoFollow(mode: FollowModeState): FollowModeState {
  if (mode.kind === 'auto') return { kind: 'off' };
  return {
    kind: 'auto',
    paused: false,
    activePeerId: null,
    speakerLockedUntilMs: 0,
  };
}

/** Pin or unpin follow to a specific collaborator avatar (resumes immediately if currently paused). */
export function togglePeerFollow(mode: FollowModeState, peerId: string | null): FollowModeState {
  if (!peerId) return { kind: 'off' };
  if (mode.kind === 'peer' && mode.peerId === peerId && !mode.paused) return { kind: 'off' };
  return { kind: 'peer', peerId, paused: false };
}

/**
 * Evaluate whether incoming collaborator activity should glide the follower's viewport,
 * wait for cross-document dwell, or fold a rapid multi-stop burst into a user-paced tour.
 */
export function evaluateFollowActivity(params: {
  mode: FollowModeState;
  memory: FollowArbiterMemory;
  sample: FollowActivitySample;
  currentDocument: string | null;
  isUserBusy: boolean;
  nowMs: number;
}): FollowDecision {
  const { mode, memory, sample, currentDocument, isUserBusy, nowMs } = params;

  if (mode.kind === 'off' || mode.paused || isUserBusy) {
    return { kind: 'ignore' };
  }

  let nextMode: FollowModeState = mode;
  if (mode.kind === 'peer') {
    if (mode.peerId !== sample.peerId) {
      return { kind: 'ignore' };
    }
  } else {
    // Auto-Follow speaker arbitration with 1500ms dwell hysteresis (`E5`).
    const lockedToOther =
      mode.activePeerId !== null &&
      mode.activePeerId !== sample.peerId &&
      nowMs < mode.speakerLockedUntilMs;
    if (lockedToOther) {
      return { kind: 'ignore' };
    }
    nextMode = {
      kind: 'auto',
      paused: false,
      activePeerId: sample.peerId,
      speakerLockedUntilMs: nowMs + SPEAKER_SWITCH_DWELL_MS,
    };
  }

  // Record burst window (`E1`) — if >= 3 distinct targets arrive within 600ms, open a tour bar.
  const key = stopKey(sample.stop);
  memory.recentBurst = memory.recentBurst.filter(
    (b) => nowMs - b.atMs <= BURST_COALESCE_WINDOW_MS,
  );
  if (!memory.recentBurst.some((b) => b.key === key)) {
    memory.recentBurst.push({ key, stop: sample.stop, atMs: nowMs });
  }
  if (memory.recentBurst.length >= BURST_TO_TOUR_THRESHOLD) {
    const stops = memory.recentBurst.map((b) => b.stop);
    memory.recentBurst = [];
    memory.pendingDocSwitch = null;
    return { kind: 'open_tour', nextMode, stops };
  }

  // Cross-document dwell (`E1`): coalesce rapid file hops for 750ms before switching files.
  const normalizedCur = currentDocument?.replace(/^\/+/, '').replace(/^pc\//, '') ?? null;
  const normalizedTarget = sample.document?.replace(/^\/+/, '').replace(/^pc\//, '') ?? null;
  if (normalizedTarget && normalizedCur && normalizedTarget !== normalizedCur) {
    const pend = memory.pendingDocSwitch;
    if (
      !pend ||
      pend.peerId !== sample.peerId ||
      pend.document !== normalizedTarget
    ) {
      memory.pendingDocSwitch = {
        peerId: sample.peerId,
        document: normalizedTarget,
        stop: sample.stop,
        firstSeenMs: nowMs,
      };
      return {
        kind: 'wait_dwell',
        nextMode,
        dwellRemainingMs: DOC_SWITCH_DWELL_MS,
      };
    }
    const elapsed = nowMs - pend.firstSeenMs;
    if (elapsed < DOC_SWITCH_DWELL_MS) {
      memory.pendingDocSwitch = { ...pend, stop: sample.stop };
      return {
        kind: 'wait_dwell',
        nextMode,
        dwellRemainingMs: DOC_SWITCH_DWELL_MS - elapsed,
      };
    }
    memory.pendingDocSwitch = null;
  } else {
    memory.pendingDocSwitch = null;
  }

  return { kind: 'follow_stop', nextMode, stop: sample.stop };
}
