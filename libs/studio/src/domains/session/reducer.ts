import type { Stamped } from '@fourthplaces/machine';
import type { DotworkState } from '../../app/state.ts';
import type { DotworkEvent } from '../../app/events.ts';
import { assignReconciled, assignReconciledKeyed } from '../../app/reconcile.ts';
import {
  buildEscapeContext,
  decideEscapeCore,
  type EscapeDecision,
} from '../../app/designerCore.ts';
import {
  bumpPreviewRevisionCore,
  selectPcFileCore,
  syncPcFilesActivePathCore,
} from '../../app/designerWorkspace.ts';
import {
  resumeFollow,
  toggleAutoFollow,
  togglePeerFollow,
  yieldFollowOnUserInput,
} from '../../session/followArbiter.ts';

export const sessionReducer = (
  draft: DotworkState,
  event: Stamped<DotworkEvent>,
  prev: DotworkState = draft,
  escapeDecision?: EscapeDecision,
): void => {
  const ss = draft.session;
  const prevSs = prev.session;
  switch (event.type) {
    case 'session/stagingUpdated': {
      assignReconciled(ss, prevSs, 'staging', event.staging);
      return;
    }
    case 'session/stagingPreviewChanged': {
      ss.staging.previewingId = event.previewingId;
      return;
    }
    case 'session/stagingCleared': {
      if (ss.staging.proposals.length > 0 || ss.staging.previewingId !== null) {
        ss.staging = { proposals: [], previewingId: null };
      }
      return;
    }
    case 'session/collaboratorsUpdated': {
      assignReconciledKeyed(ss, prevSs, 'collaborators', event.collaborators, (p) => p.id);
      if (ss.followingPeerId && !event.collaborators.some((p) => p.id === ss.followingPeerId)) {
        ss.followingPeerId = null;
      }
      const fm = ss.followMode;
      if (
        fm.kind === 'peer' &&
        !event.collaborators.some((p) => p.id === fm.peerId)
      ) {
        ss.followMode = { kind: 'off' };
      } else if (
        fm.kind === 'auto' &&
        fm.activePeerId &&
        !event.collaborators.some((p) => p.id === fm.activePeerId)
      ) {
        ss.followMode = { ...fm, activePeerId: null, speakerLockedUntilMs: 0 };
      }
      return;
    }
    case 'session/followPeerToggled': {
      const nextMode = togglePeerFollow(ss.followMode, event.peerId);
      ss.followMode = nextMode;
      ss.followingPeerId = nextMode.kind === 'peer' ? nextMode.peerId : null;
      return;
    }
    case 'session/autoFollowToggled': {
      const nextMode = toggleAutoFollow(ss.followMode);
      ss.followMode = nextMode;
      ss.followingPeerId = null;
      return;
    }
    case 'session/followResumed': {
      ss.followMode = resumeFollow(ss.followMode);
      return;
    }
    case 'session/followModeUpdated': {
      ss.followMode = event.mode;
      ss.followingPeerId =
        event.mode.kind === 'peer' && !event.mode.paused ? event.mode.peerId : null;
      return;
    }
    case 'session/attentionBeaconSet': {
      ss.activeBeacon = event.beacon;
      return;
    }
    case 'session/attentionNudgeSet': {
      ss.attentionNudge = event.nudge;
      return;
    }
    case 'session/backSnapshotPushed': {
      const next = [...ss.backStack, event.snapshot];
      ss.backStack = next.slice(-8);
      return;
    }
    case 'session/backSnapshotPopped': {
      if (ss.backStack.length > 0) {
        ss.backStack = ss.backStack.slice(0, -1);
      }
      return;
    }
    case 'session/steeringPeerMuted': {
      if (!ss.mutedSteeringPeers.includes(event.peerId)) {
        ss.mutedSteeringPeers = [...ss.mutedSteeringPeers, event.peerId];
      }
      return;
    }
    case 'ui/canvasPanned':
    case 'ui/canvasZoomReset': {
      if (ss.followingPeerId) ss.followingPeerId = null;
      const nextMode = yieldFollowOnUserInput(ss.followMode);
      if (nextMode !== ss.followMode) {
        ss.followMode = nextMode;
      }
      return;
    }
    case 'ui/escapePressed': {
      if (ss.activeBeacon) ss.activeBeacon = null;
      if (ss.attentionNudge) ss.attentionNudge = null;
      const decision = escapeDecision ?? decideEscapeCore(buildEscapeContext(prev));
      if (decision.kind === 'exitDoodleMode') {
        ss.doodleMode = 'off';
        return;
      }
      if (decision.kind === 'exitFollowMode') {
        if (ss.followingPeerId) ss.followingPeerId = null;
        ss.followMode =
          ss.followMode.kind !== 'off' && ss.followMode.paused
            ? { kind: 'off' }
            : yieldFollowOnUserInput(ss.followMode);
      }
      return;
    }
    case 'session/agentStepReceived': {
      ss.liveAgentSteps = [
        ...ss.liveAgentSteps.filter((s) => s.step !== event.step.step),
        event.step,
      ];
      return;
    }
    case 'session/agentStepsCleared': {
      ss.liveAgentSteps = [];
      ss.activeSwarm = null;
      return;
    }
    case 'ui/turnCancelled': {
      ss.activeSwarm = null;
      return;
    }
    case 'session/swarmStarted': {
      ss.activeSwarm = {
        runId: event.runId,
        mode: event.mode,
        workers: [],
      };
      return;
    }
    case 'session/swarmWorkerUpdated': {
      if (!ss.activeSwarm || ss.activeSwarm.runId !== event.runId) {
        ss.activeSwarm = {
          runId: event.runId,
          mode: 'divide_and_conquer',
          workers: [event.worker],
        };
        return;
      }
      const idx = ss.activeSwarm.workers.findIndex((w) => w.workerId === event.worker.workerId);
      if (idx >= 0) {
        ss.activeSwarm.workers[idx] = {
          ...ss.activeSwarm.workers[idx]!,
          ...event.worker,
        };
      } else {
        ss.activeSwarm.workers.push(event.worker);
      }
      return;
    }
    case 'session/swarmFinished': {
      if (ss.activeSwarm?.runId === event.runId) {
        ss.activeSwarm = null;
      }
      ss.pendingArtboards = ss.pendingArtboards.filter((a) => a.runId !== event.runId);
      return;
    }
    case 'session/pendingArtboardUpserted': {
      const idx = ss.pendingArtboards.findIndex(
        (a) => a.id === event.artboard.id || a.name === event.artboard.name,
      );
      if (idx >= 0) {
        ss.pendingArtboards[idx] = {
          ...ss.pendingArtboards[idx]!,
          ...event.artboard,
        };
      } else {
        ss.pendingArtboards.push(event.artboard);
      }
      return;
    }
    case 'session/pendingArtboardSettled': {
      ss.pendingArtboards = ss.pendingArtboards.map((a) =>
        a.id === event.id || a.name === event.id ? { ...a, phase: 'settling' as const } : a,
      );
      return;
    }
    case 'session/pendingArtboardRemoved': {
      ss.pendingArtboards = ss.pendingArtboards.filter(
        (a) => a.id !== event.id && a.name !== event.id,
      );
      return;
    }
    case 'ui/filmstripCaptureStarted': {
      ss.filmstripLoading = true;
      return;
    }
    case 'session/filmstripCaptured': {
      ss.filmstripFrames = event.frames;
      ss.filmstripLoading = false;
      return;
    }
    case 'ui/filmstripCleared': {
      ss.filmstripFrames = [];
      ss.filmstripLoading = false;
      return;
    }
    case 'session/pcTreeUpdated': {
      const prevTree = prevSs.pcTree;
      const next = event.tree;
      if (
        prevTree &&
        next &&
        prevTree.entry === next.entry &&
        typeof prevTree.revision === 'number' &&
        typeof next.revision === 'number' &&
        prevTree.revision > 0 &&
        next.revision > 0 &&
        next.revision < prevTree.revision
      ) {
        return;
      }
      assignReconciled(ss, prevSs, 'pcTree', next);
      if (next && ss.pendingArtboards.length > 0 && Array.isArray(next.nodes)) {
        const committedNames = new Set<string>();
        const collectLabels = (nodes: typeof next.nodes) => {
          for (const n of nodes) {
            if (n.label) committedNames.add(n.label);
            if (n.componentRef) committedNames.add(n.componentRef);
            if (Array.isArray(n.children) && n.children.length > 0) {
              collectLabels(n.children);
            }
          }
        };
        collectLabels(next.nodes);
        ss.pendingArtboards = ss.pendingArtboards.map((a) =>
          a.phase === 'loading' && committedNames.has(a.name)
            ? { ...a, phase: 'settling' as const }
            : a,
        );
      }
      return;
    }
    case 'session/activePcPathChanged': {
      // Non-null selections go through the portable core; `null` (clear) stays Web-only.
      ss.activePcPath = event.path ? selectPcFileCore(ss.activePcPath, event.path) : event.path;
      if (event.path) {
        for (const page of ss.pcPages) {
          const isActive = page.path === event.path;
          if (page.active !== isActive) page.active = isActive;
        }
      }
      return;
    }
    case 'session/pcPagesLoaded': {
      assignReconciledKeyed(ss, prevSs, 'pcPages', event.entries, (e) => e.path);
      assignReconciled(ss, prevSs, 'pcProjectIndex', event.index);
      if (!ss.activePcPath && event.entries.length > 0) {
        // Core first-file fallback, with the Web server-flagged `active` page preferred.
        const next = syncPcFilesActivePathCore(null, event.entries);
        if (next) ss.activePcPath = next;
      }
      return;
    }
    case 'session/previewRevisionBumped': {
      ss.previewRevision = bumpPreviewRevisionCore(ss.previewRevision);
      return;
    }
    case 'session/doodleStrokesReplaced': {
      assignReconciledKeyed(ss, prevSs, 'doodleStrokes', event.strokes, (st) => st.id);
      if (event.strokes.length === 0 && ss.doodlesDimmed) ss.doodlesDimmed = false;
      return;
    }
    case 'session/doodleStrokeUpserted': {
      const idx = ss.doodleStrokes.findIndex((s) => s.id === event.stroke.id);
      if (idx >= 0) {
        ss.doodleStrokes[idx] = event.stroke;
      } else {
        ss.doodleStrokes.push(event.stroke);
      }
      ss.doodlesDimmed = false;
      return;
    }
    case 'session/doodleStrokeErased': {
      ss.doodleStrokes = ss.doodleStrokes.filter((s) => s.id !== event.strokeId);
      if (ss.doodleStrokes.length === 0) ss.doodlesDimmed = false;
      return;
    }
    case 'session/doodleCleared': {
      if (event.docPath) {
        const clean = event.docPath.replace(/^\/+/, '').replace(/^pc\//, '');
        ss.doodleStrokes = ss.doodleStrokes.filter(
          (s) => (s.document ?? '').replace(/^\/+/, '').replace(/^pc\//, '') !== clean,
        );
      } else {
        ss.doodleStrokes = [];
      }
      ss.doodlesDimmed = false;
      return;
    }
    case 'ui/doodleModeChanged': {
      ss.doodleMode = event.mode;
      if (event.mode !== 'off') ss.doodlesDimmed = false;
      return;
    }
    case 'ui/commentModeToggled': {
      ss.doodleMode = 'off';
      return;
    }
    case 'ui/doodleColorChanged': {
      ss.doodleColor = event.color;
      return;
    }
    case 'ui/doodlesDimmedToggled': {
      ss.doodlesDimmed = event.dimmed ?? !ss.doodlesDimmed;
      return;
    }
    case 'designer/turnFinished': {
      if (ss.doodleStrokes.length > 0) {
        ss.doodlesDimmed = true;
      }
      return;
    }
    case 'session/synthesisProgressReceived': {
      ss.synthesisProgress = event.progress;
      return;
    }
    case 'session/synthesisProgressCleared': {
      ss.synthesisProgress = null;
      return;
    }
    case 'session/workspaceCommitted': {
      // Automatically tuck the pen away when newly synthesized art lands so the canvas shines cleanly.
      if (ss.doodleMode !== 'off') {
        ss.doodleMode = 'off';
      }
      return;
    }
    case 'notes/roomSynced': {
      for (const thread of event.threads) {
        if (thread.readCursors && typeof thread.readCursors === 'object') {
          ss.readCursorsByThread[thread.id] = { ...thread.readCursors };
        }
      }
      return;
    }
    case 'session/readCursorsUpdated': {
      ss.readCursorsByThread[event.threadId] = { ...event.cursors };
      return;
    }
    default:
      return;
  }
};
