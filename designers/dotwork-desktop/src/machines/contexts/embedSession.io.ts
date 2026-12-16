import type { RenderEnginePlugin } from '@dotwork/stage-protocol';
import type { StudioSessionSnapshot } from '@dotwork/studio';
import type { EmbedSessionListItem } from '../../components/embedSessionTypes.ts';
import { defineEmbedSessionIo, type EmbedSessionPorts } from './embedSession.gen.ts';

export interface EmbedSessionHostPort {
  listSessions(server: string, signal: AbortSignal): Promise<readonly EmbedSessionListItem[]>;
  openSession(
    input: {
      readonly server: string;
      readonly openPath: string;
      readonly requestedSessionId: string | null;
    },
    signal: AbortSignal,
  ): Promise<{
    readonly sessionId: string;
    readonly endpoint: string;
    readonly snapshot: StudioSessionSnapshot | null;
    readonly sourcePath: string;
  }>;
  fetchSession(
    input: { readonly sessionId: string; readonly endpoint: string },
    signal: AbortSignal,
  ): Promise<{
    readonly found: boolean;
    readonly sessionId: string;
    readonly snapshot: StudioSessionSnapshot | null;
  }>;
  loadPlugins(
    input: {
      readonly server: string;
      readonly sessionId: string;
      readonly endpoint: string;
      readonly snapshot: StudioSessionSnapshot;
      readonly surface: string;
    },
    signal: AbortSignal,
  ): Promise<readonly RenderEnginePlugin[]>;
  flushHostHandoff(input: {
    readonly sessionId: string;
    readonly focusUri: string | null;
    readonly followPrincipalId: string | null;
    readonly hasFollow: boolean;
  }): void;
  engage?: () => () => void;
}

export interface TypedEmbedSessionPorts extends EmbedSessionPorts {
  readonly embedHost: EmbedSessionHostPort;
}

export const embedSessionIo = defineEmbedSessionIo<TypedEmbedSessionPorts>({
  effects: {
    async listSessions(_input, ctx) {
      try {
        const sessions = await ctx.embedHost.listSessions(ctx.data.server, ctx.signal);
        return ctx.ok(sessions);
      } catch (err) {
        return ctx.fail(err instanceof Error ? err.message : String(err));
      }
    },

    async openSession(_input, ctx) {
      try {
        const openPath = ctx.data.openPath;
        if (!openPath) {
          return ctx.fail('Pass ?session=<id> or ?open=<path>.');
        }
        const res = await ctx.embedHost.openSession(
          {
            server: ctx.data.server,
            openPath,
            requestedSessionId: ctx.data.requestedSessionId,
          },
          ctx.signal,
        );
        return ctx.ok(res.sessionId, res.endpoint, res.snapshot, res.sourcePath);
      } catch (err) {
        return ctx.fail(err instanceof Error ? err.message : String(err));
      }
    },

    async fetchSession(input, ctx) {
      try {
        const res = await ctx.embedHost.fetchSession(
          { sessionId: input.sessionId, endpoint: input.endpoint },
          ctx.signal,
        );
        return ctx.ok(res.found, res.sessionId, res.snapshot);
      } catch (err) {
        return ctx.fail(err instanceof Error ? err.message : String(err));
      }
    },

    async loadPlugins(input, ctx) {
      try {
        const plugins = await ctx.embedHost.loadPlugins(
          {
            server: ctx.data.server,
            sessionId: input.sessionId,
            endpoint: input.endpoint,
            snapshot: input.snapshot,
            surface: ctx.data.surface,
          },
          ctx.signal,
        );
        return ctx.ok(plugins);
      } catch (err) {
        return ctx.fail(err instanceof Error ? err.message : String(err));
      }
    },

    async flushHostHandoff(_input, ctx) {
      try {
        const sdata = ctx.data.session;
        const resolved = sdata.resolved;
        if (!resolved) return ctx.ok();
        if (sdata.pendingFocusUri !== null || sdata.hasPendingFollow) {
          ctx.embedHost.flushHostHandoff({
            sessionId: resolved.sessionId,
            focusUri: sdata.pendingFocusUri,
            followPrincipalId: sdata.pendingFollowPrincipalId,
            hasFollow: sdata.hasPendingFollow,
          });
        }
        return ctx.ok();
      } catch (err) {
        return ctx.fail(err instanceof Error ? err.message : String(err));
      }
    },
  },
  resources: {
    engagementPort(_item, ctx) {
      return ctx.embedHost.engage?.() ?? (() => {});
    },
  },
});
