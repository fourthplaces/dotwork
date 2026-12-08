import type { Recipe } from '@fourthplaces/machine';
import type { DotworkState } from '../../app/state.ts';
import type { DotworkEvent } from '../../app/events.ts';
import {
  resumeFollow,
  toggleAutoFollow,
  togglePeerFollow,
  yieldFollowOnUserInput,
} from '../../session/followArbiter.ts';

export const sessionReducer: Recipe<DotworkState, DotworkEvent> = (draft, event) => {
  const ss = draft.session;
  switch (event.type) {
    case 'session/stagingUpdated': {
      ss.staging = event.staging;
      return;
    }
    case 'session/stagingPreviewChanged': {
      ss.staging.previewingId = event.previewingId;
      return;
    }
    case 'session/stagingCleared': {
      ss.staging = { proposals: [], previewingId: null };
      return;
    }
    case 'session/collaboratorsUpdated': {
      ss.collaborators = event.collaborators;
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
      ss.followMode = yieldFollowOnUserInput(ss.followMode);
      return;
    }
    case 'ui/escapePressed': {
      if (ss.activeBeacon) ss.activeBeacon = null;
      if (ss.attentionNudge) ss.attentionNudge = null;
      if (
        draft.modals.doodle ||
        draft.modals.newProject ||
        draft.workspace.previewMode ||
        draft.canvas.placingComment ||
        draft.workspace.designPopover
      ) {
        return;
      }
      if (ss.doodleMode !== 'off') {
        ss.doodleMode = 'off';
        return;
      }
      // Only cancel Follow Mode if selection/scope had nothing left to unwind
      if (
        !draft.selection.draftPin &&
        !draft.selection.pinId &&
        !draft.selection.focusedEntityId &&
        !draft.selection.entityId &&
        draft.selection.scopeStack.length <= 1
      ) {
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
      const prev = ss.pcTree;
      const next = event.tree;
      if (
        prev &&
        next &&
        prev.entry === next.entry &&
        typeof prev.revision === 'number' &&
        typeof next.revision === 'number' &&
        prev.revision > 0 &&
        next.revision > 0 &&
        next.revision < prev.revision
      ) {
        return;
      }
      ss.pcTree = next;
      return;
    }
    case 'session/activePcPathChanged': {
      ss.activePcPath = event.path;
      if (event.path) {
        ss.pcPages = ss.pcPages.map((e) => ({ ...e, active: e.path === event.path }));
      }
      return;
    }
    case 'session/pcPagesLoaded': {
      ss.pcPages = event.entries;
      ss.pcProjectIndex = event.index;
      if (!ss.activePcPath && event.entries.length > 0) {
        const activeEntry = event.entries.find((e) => e.active) ?? event.entries[0];
        if (activeEntry) {
          ss.activePcPath = activeEntry.path;
        }
      }
      return;
    }
    case 'session/previewRevisionBumped': {
      ss.previewRevision += 1;
      return;
    }
    case 'session/refactorSuggestionsReceived': {
      const byId = new Map(ss.refactorSuggestions.map((s) => [s.id, s]));
      for (const s of event.suggestions) {
        if (s?.id && s?.suggestedOp) {
          byId.set(s.id, s);
        }
      }
      ss.refactorSuggestions = [...byId.values()].slice(-6);
      return;
    }
    case 'ui/refactorSuggestionDismissed': {
      ss.refactorSuggestions = ss.refactorSuggestions.filter((s) => s.id !== event.suggestionId);
      return;
    }
    case 'session/doodleStrokesReplaced': {
      ss.doodleStrokes = event.strokes;
      if (event.strokes.length === 0) ss.doodlesDimmed = false;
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
