import { defineDesignerIo } from './designer.gen.ts';
import type {
  AiHostPatchProposal,
  ChatRunSettings,
  DesignerModelOption,
  DesignerPatch,
  NoteReply,
  QueuedMessageAttachment,
  ThreadAnchor,
} from './types.gen.ts';

export interface DesignerHostPort {
  readonly fetchStatus: (signal: AbortSignal) => Promise<{
    readonly ready: boolean;
    readonly provider: string | null;
    readonly model: string | null;
    readonly fastModel: string | null;
    readonly availableModels: ReadonlyArray<DesignerModelOption>;
  }>;
  readonly captureFrames: (
    requestId: string,
    times: ReadonlyArray<number>,
    signal: AbortSignal,
  ) => Promise<ReadonlyArray<string>>;
  readonly executeTurn: (
    req: {
      readonly callId: string;
      readonly projectId: string;
      readonly entityId: string | null;
      readonly pinId: string | null;
      readonly hostGeneration: number;
      readonly docRevision: number;
      readonly text: string;
      readonly at: string;
      readonly anchor: ThreadAnchor | null;
      readonly attachments: ReadonlyArray<QueuedMessageAttachment>;
      readonly frames: ReadonlyArray<string>;
      readonly runSettings: ChatRunSettings | null;
    },
    emit: {
      readonly phaseChanged: (phase: 'drafting' | 'watching' | 'refining') => void;
    },
    signal: AbortSignal,
  ) => Promise<{
    readonly callId: string;
    readonly projectId: string;
    readonly hostGeneration: number;
    readonly docRevision: number;
    readonly noteId: string;
    readonly reply: NoteReply;
    readonly hostPatch: AiHostPatchProposal | null;
    readonly translatedPatch: DesignerPatch | null;
  }>;
  readonly cancelTurn: (signal: AbortSignal) => Promise<void>;
  readonly cancelWorker: (runId: string, workerId: string, signal: AbortSignal) => Promise<void>;
  readonly steerTurn: (
    req: { readonly text: string; readonly threadId: string },
    signal: AbortSignal,
  ) => Promise<boolean>;
}

export const designerIo = defineDesignerIo<{ readonly designerHost: DesignerHostPort }>({
  effects: {
    async fetchStatus(_input, ctx) {
      try {
        const res = await ctx.designerHost.fetchStatus(ctx.signal);
        return ctx.ok(
          res.ready,
          res.provider,
          res.model,
          res.fastModel,
          res.availableModels,
        );
      } catch {
        return ctx.fail();
      }
    },
    async captureFrames(input, ctx) {
      try {
        const frames = await ctx.designerHost.captureFrames(
          `${input.callId}-pre`,
          [0],
          ctx.signal,
        );
        return ctx.ok(frames);
      } catch {
        return ctx.fail();
      }
    },
    async executeTurn(input, ctx) {
      try {
        const res = await ctx.designerHost.executeTurn(
          {
            callId: input.callId,
            projectId: input.projectId,
            entityId: input.targetEntityId,
            pinId: input.pinId,
            hostGeneration: input.hostGeneration,
            docRevision: input.docRevision,
            text: ctx.data.activeText,
            at: ctx.data.activeAt,
            anchor: ctx.data.activeAnchor,
            attachments: ctx.data.activeAttachments,
            frames: ctx.data.activeFrames,
            runSettings: ctx.data.runSettings,
          },
          ctx.emit,
          ctx.signal,
        );
        return ctx.ok(
          res.callId,
          res.projectId,
          res.hostGeneration,
          res.docRevision,
          res.noteId,
          res.reply,
          res.hostPatch,
          res.translatedPatch,
        );
      } catch (err) {
        return ctx.fail(
          input.callId,
          err instanceof Error ? err.message : 'Designer request failed.',
        );
      }
    },
    async cancelTurn(_input, ctx) {
      try {
        await ctx.designerHost.cancelTurn(ctx.signal);
        return ctx.ok();
      } catch {
        return ctx.fail();
      }
    },
    async cancelWorker(input, ctx) {
      try {
        await ctx.designerHost.cancelWorker(input.runId, input.workerId, ctx.signal);
        return ctx.ok();
      } catch {
        return ctx.fail();
      }
    },
    async steerTurn(input, ctx) {
      try {
        const steered = await ctx.designerHost.steerTurn(
          { text: input.text, threadId: input.pinId ?? 'main' },
          ctx.signal,
        );
        return ctx.ok(steered);
      } catch {
        return ctx.fail();
      }
    },
  },
});
