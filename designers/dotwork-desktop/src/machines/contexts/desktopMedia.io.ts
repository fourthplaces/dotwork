import type { DropActionSpec } from '@dotwork/stage-protocol';
import type {
  CreatedFromMediaReply,
  OpenedTab,
  PendingDropAction,
  SynthesisProgressState,
} from '../../machine/types.ts';
import {
  defineDesktopMediaIo,
  type DesktopMediaPorts,
  type IngestRequest,
  type SynthesisTarget,
} from './desktopMedia.gen.ts';

export interface DesktopMediaIngestResult {
  readonly outcome:
    | 'cancelled'
    | 'stylePicker'
    | 'dropPrompt'
    | 'autoPipeline'
    | 'openedTab'
    | 'attachedOnly';
  readonly pendingMedia?: CreatedFromMediaReply | null;
  readonly pendingDrop?: PendingDropAction | null;
  readonly autoTab?: OpenedTab | null;
  readonly autoSessionId?: string | null;
  readonly autoAction?: DropActionSpec | null;
  readonly autoLabel?: string | null;
  readonly autoStages?: readonly string[];
  readonly openedTab?: OpenedTab | null;
  readonly openedSessionId?: string | null;
}

export interface DesktopMediaHostPort {
  ingestMedia(
    request: IngestRequest,
    signal: AbortSignal,
  ): Promise<DesktopMediaIngestResult>;
  applyStyle(
    input: {
      readonly pending: CreatedFromMediaReply;
      readonly styleId: string;
      readonly artDirection: string | null;
      readonly expectedTarget: string | null;
    },
    signal: AbortSignal,
  ): Promise<{ readonly updated: OpenedTab; readonly sessionId: string; readonly notice: string }>;
  clearPendingSources(endpoint: string, signal: AbortSignal): Promise<void>;
  executeDropAction(
    input: { readonly tab: OpenedTab; readonly action: DropActionSpec },
    signal: AbortSignal,
  ): Promise<{ readonly sessionId: string; readonly synthesized: boolean; readonly notice: string }>;
  subscribeSynthesisStream(
    target: SynthesisTarget,
    onProgress: (progress: SynthesisProgressState) => void,
    signal: AbortSignal,
  ): () => void;
}

export interface TypedDesktopMediaPorts extends DesktopMediaPorts {
  readonly desktopHost: DesktopMediaHostPort;
}

export const desktopMediaIo = defineDesktopMediaIo<TypedDesktopMediaPorts>({
  effects: {
    async ingestMedia(input, ctx) {
      try {
        const res = await ctx.desktopHost.ingestMedia(input.request, ctx.signal);
        return ctx.ok(
          res.outcome,
          res.pendingMedia ?? null,
          res.pendingDrop ?? null,
          res.autoTab ?? null,
          res.autoSessionId ?? null,
          res.autoAction ?? null,
          res.autoLabel ?? null,
          res.autoStages ?? [],
          res.openedTab ?? null,
          res.openedSessionId ?? null,
        );
      } catch (err) {
        return ctx.fail(err instanceof Error ? err.message : String(err));
      }
    },

    async applyStyle(input, ctx) {
      try {
        const res = await ctx.desktopHost.applyStyle(
          {
            pending: input.pending,
            styleId: input.styleId,
            artDirection: input.artDirection,
            expectedTarget: input.expectedTarget,
          },
          ctx.signal,
        );
        return ctx.ok(res.updated, res.sessionId, true, true, res.notice);
      } catch (err) {
        return ctx.fail(err instanceof Error ? err.message : String(err));
      }
    },

    async clearPendingSources(_input, ctx) {
      try {
        const endpoint = ctx.data.pendingClearEndpoint;
        if (endpoint) {
          await ctx.desktopHost.clearPendingSources(endpoint, ctx.signal);
        }
        return ctx.ok();
      } catch (err) {
        return ctx.fail(err instanceof Error ? err.message : String(err));
      }
    },

    async executeDropAction(input, ctx) {
      try {
        const res = await ctx.desktopHost.executeDropAction(
          { tab: input.tab, action: input.action },
          ctx.signal,
        );
        return ctx.ok(res.sessionId, res.synthesized, res.notice);
      } catch (err) {
        return ctx.fail(err instanceof Error ? err.message : String(err));
      }
    },
  },

  resources: {
    synthesisStream(target, ctx) {
      return ctx.desktopHost.subscribeSynthesisStream(
        target,
        (progress) => ctx.emit.progress(progress),
        ctx.signal,
      );
    },
  },
});
