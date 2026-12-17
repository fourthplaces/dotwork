import type { RenderEnginePlugin, StudioSessionSnapshot } from './types.gen.ts';
import {
  defineEmbedSessionPure,
  type EmbedSessionSessionData,
  type EmbedSessionSessionState,
  type EmbedView,
} from './embedSession.gen.ts';

function buildEndpoint(server: string, sessionId: string): string {
  return `${server}/api/dotwork/sessions/${encodeURIComponent(sessionId)}`;
}

function resetRunFields(data: EmbedSessionSessionData): void {
  data.resolved = null;
  data.engineOverride = null;
  data.waitingMessage = null;
  data.error = null;
}

function routeRetry<TOpen, TPoll>(
  next: {
    readonly opening: () => TOpen;
    readonly polling: (fields: {
      readonly sessionId: string;
      readonly endpoint: string;
      readonly sourcePath: string;
    }) => TPoll;
  },
  data: EmbedSessionSessionData,
  fallbackSessionId: string,
  fallbackSourcePath: string,
): TOpen | TPoll {
  resetRunFields(data);
  if (data.openPath) {
    return next.opening();
  }
  const sid = data.requestedSessionId ?? fallbackSessionId;
  return next.polling({
    sessionId: sid,
    endpoint: buildEndpoint(data.server, sid),
    sourcePath: data.openPath ?? fallbackSourcePath,
  });
}

function finishLoadPlugins<TSettling, TActive>(
  s: {
    readonly sessionId: string;
    readonly endpoint: string;
    readonly snapshot: StudioSessionSnapshot;
    readonly sourcePath: string;
  },
  plugins: readonly RenderEnginePlugin[],
  next: {
    readonly 'ready.settling': (fields: {
      readonly sessionId: string;
      readonly endpoint: string;
      readonly sourcePath: string;
    }) => TSettling;
    readonly 'ready.active': (fields: {
      readonly sessionId: string;
      readonly endpoint: string;
      readonly sourcePath: string;
    }) => TActive;
  },
  data: EmbedSessionSessionData,
): TSettling | TActive {
  data.resolved = {
    sessionId: s.sessionId,
    endpoint: s.endpoint,
    snapshot: s.snapshot,
    sourcePath: s.sourcePath,
    customPlugins: plugins.slice(),
  };
  data.waitingMessage = null;
  data.error = null;
  data.engineOverride = null;
  if (data.pendingFocusUri !== null || data.hasPendingFollow) {
    return next['ready.settling']({
      sessionId: s.sessionId,
      endpoint: s.endpoint,
      sourcePath: s.sourcePath,
    });
  }
  return next['ready.active']({
    sessionId: s.sessionId,
    endpoint: s.endpoint,
    sourcePath: s.sourcePath,
  });
}

function phaseForState(state: EmbedSessionSessionState['state']): EmbedView['phase'] {
  if (state === 'idle') return 'idle';
  if (state === 'launcher') return 'launcher';
  if (state === 'failed') return 'error';
  if (state === 'ready.settling' || state === 'ready.active') return 'ready';
  return 'loading';
}

export const embedSessionPure = defineEmbedSessionPure({
  session: {
    root: {
      started(_s, ev, next, data) {
        data.server = ev.server;
        data.openPath = ev.openPath;
        data.requestedSessionId = ev.sessionId;
        data.surface = ev.surface;
        resetRunFields(data);
        if (ev.openPath) {
          return next.opening();
        }
        if (ev.sessionId) {
          return next.polling({
            sessionId: ev.sessionId,
            endpoint: buildEndpoint(ev.server, ev.sessionId),
            sourcePath: ev.sessionId,
          });
        }
        return next.launcher();
      },
      'flushHostHandoff.ok'(s, _ev, data) {
        if (s.state === 'ready.active') {
          data.pendingFocusUri = null;
          data.pendingFollowPrincipalId = null;
          data.hasPendingFollow = false;
        }
      },
      'flushHostHandoff.fail'(s, _ev, data) {
        if (s.state === 'ready.active') {
          data.pendingFocusUri = null;
          data.pendingFollowPrincipalId = null;
          data.hasPendingFollow = false;
        }
      },
    },

    opening: {
      'openSession.ok'(_s, ev, next) {
        if (ev.snapshot) {
          return next.loadingPlugins({
            sessionId: ev.sessionId,
            endpoint: ev.endpoint,
            snapshot: ev.snapshot,
            sourcePath: ev.sourcePath,
          });
        }
        return next.polling({
          sessionId: ev.sessionId,
          endpoint: ev.endpoint,
          sourcePath: ev.sourcePath,
        });
      },
      'openSession.fail'(_s, ev, next, data) {
        data.resolved = null;
        data.waitingMessage = null;
        data.error = ev.msg || 'Failed to open Dotwork session';
        return next.failed();
      },
    },

    'polling.fetching': {
      'fetchSession.ok'(s, ev, next, data) {
        if (ev.found && ev.snapshot) {
          data.waitingMessage = null;
          const sid = ev.sessionId || s.sessionId;
          return next.loadingPlugins({
            sessionId: sid,
            endpoint: buildEndpoint(data.server, sid),
            snapshot: ev.snapshot,
            sourcePath: s.sourcePath,
          });
        }
        data.waitingMessage = `Waiting for session “${s.sessionId}” to open…`;
        return next['polling.backoff']();
      },
      'fetchSession.fail'(_s, ev, next, data) {
        data.resolved = null;
        data.waitingMessage = null;
        data.error = ev.msg || 'Failed to load Dotwork session';
        return next.failed();
      },
    },

    loadingPlugins: {
      'after:30s'(s, _ev, next, data) {
        data.resolved = {
          sessionId: s.sessionId,
          endpoint: s.endpoint,
          snapshot: s.snapshot,
          sourcePath: s.sourcePath,
          customPlugins: [],
        };
        data.waitingMessage = null;
        data.error = null;
        return next['ready.active']({
          sessionId: s.sessionId,
          endpoint: s.endpoint,
          sourcePath: s.sourcePath,
        });
      },
      retryRequested(s, _ev, next, data) {
        return routeRetry(next, data, s.sessionId, s.sourcePath);
      },
      'loadPlugins.ok'(s, ev, next, data) {
        return finishLoadPlugins(s, ev.plugins, next, data);
      },
      'loadPlugins.fail'(s, _ev, next, data) {
        return finishLoadPlugins(s, [], next, data);
      },
    },

    ready: {
      retryRequested(s, _ev, next, data) {
        return routeRetry(next, data, s.sessionId, s.sourcePath);
      },
    },

    failed: {
      retryRequested(_s, _ev, next, data) {
        resetRunFields(data);
        if (data.openPath) {
          return next.opening();
        }
        if (data.requestedSessionId) {
          return next.polling({
            sessionId: data.requestedSessionId,
            endpoint: buildEndpoint(data.server, data.requestedSessionId),
            sourcePath: data.requestedSessionId,
          });
        }
        return next.launcher();
      },
    },

  properties: {
    'ready always holds a resolved session and error phase always carries an error message'(
      _before,
      after,
    ) {
      if (after.session.state === 'ready.settling' || after.session.state === 'ready.active') {
        return (
          after.sessionData.resolved !== null &&
          after.sessionData.resolved.sessionId === after.session.sessionId &&
          after.sessionData.error === null
        );
      }
      if (after.session.state === 'failed') {
        return (
          after.sessionData.resolved === null &&
          typeof after.sessionData.error === 'string' &&
          after.sessionData.error.length > 0
        );
      }
      if (after.session.state === 'idle' || after.session.state === 'launcher') {
        return after.sessionData.resolved === null;
      }
      return true;
    },
  },
  },
  engagement: {
    disengaged: {
      engagementChanged(_s, ev, next) {
        return ev.engaged ? next.engaged() : next.stay();
      },
    },
    engaged: {
      engagementChanged(_s, ev, next) {
        return ev.engaged ? next.stay() : next.disengaged();
      },
    },
    properties: {
      'engagementChanged(false) always returns engagement to disengaged'(_before, after, ev) {
        if (ev.type === 'engagementChanged' && !ev.engaged) {
          return after.engagement.state === 'disengaged';
        }
        return true;
      },
    },
  },

  views: {
    ui(state, data): EmbedView {
      const phase = phaseForState(state.state);
      return {
        phase,
        loading: phase === 'loading',
        waitingMessage: data.waitingMessage,
        error: data.error,
        sessions: data.sessions,
        resolved: data.resolved,
        engineOverride: data.engineOverride,
        compactViewport: data.compactViewport,
        pathInput: data.pathInput,
      };
    },
  },
});
