import { defineStudioShellIo } from './studioShell.gen.ts';
import type {
  EscalationItem,
  NoteItem,
  PersistedBoardSnapshot,
  ProjectOverrides,
  ProjectSummary,
  SourceItem,
  WorkspaceAiStandardsConfig,
} from './types.gen.ts';

export interface StudioShellHostPort {
  readonly fetchStandards: (signal: AbortSignal) => Promise<{
    readonly standards: WorkspaceAiStandardsConfig | null;
    readonly tomlSnippet: string | null;
    readonly syncedToDisk: boolean;
  } | null>;
  readonly saveStandards: (
    standards: WorkspaceAiStandardsConfig,
    signal: AbortSignal,
  ) => Promise<{
    readonly ok: boolean;
    readonly tomlSnippet: string | null;
    readonly syncedToDisk: boolean;
  }>;
  readonly hydrateStore: (signal: AbortSignal) => Promise<{
    readonly overridesByProject: Readonly<Record<string, ProjectOverrides>>;
    readonly customProjects: ReadonlyArray<ProjectSummary>;
    readonly renderBoardsByProject: Readonly<Record<string, PersistedBoardSnapshot>>;
    readonly notes: ReadonlyArray<NoteItem> | null;
    readonly sources: ReadonlyArray<SourceItem> | null;
    readonly escalations: ReadonlyArray<EscalationItem> | null;
  }>;
  readonly flushStudioState: (
    payload: {
      readonly overrides: Readonly<Record<string, ProjectOverrides>>;
      readonly customProjects: ReadonlyArray<ProjectSummary>;
      readonly renderBoards: Readonly<Record<string, PersistedBoardSnapshot>>;
    },
    signal: AbortSignal,
  ) => Promise<void>;
  readonly persistNotes: (
    callId: string,
    notes: ReadonlyArray<NoteItem>,
    signal: AbortSignal,
  ) => Promise<void>;
  readonly saveDoodle: (
    req: {
      readonly callId: string;
      readonly projectId: string | null;
      readonly title: string;
      readonly dataUrl: string;
    },
    signal: AbortSignal,
  ) => Promise<SourceItem>;
  readonly saveEscalation: (
    req: {
      readonly callId: string;
      readonly projectId: string;
      readonly projectTitle: string;
      readonly entityId: string | null;
      readonly title: string;
      readonly userRequest: string;
      readonly whyBlocked: string;
    },
    signal: AbortSignal,
  ) => Promise<EscalationItem>;
  readonly copyText: (text: string) => Promise<void> | void;
  readonly syncAppearance: (
    key: string,
    emitHydrated: (theme: 'dark' | 'light' | 'atelier', density: 'default' | 'compact') => void,
  ) => () => void;
}

export const studioShellIo = defineStudioShellIo<{ readonly workspaceHost: StudioShellHostPort }>({
  effects: {
    async fetchStandards(_input, ctx) {
      try {
        const res = await ctx.workspaceHost.fetchStandards(ctx.signal);
        if (!res) return ctx.fail();
        return ctx.ok(res.standards, res.tomlSnippet, res.syncedToDisk);
      } catch {
        return ctx.fail();
      }
    },
    async saveStandards(_input, ctx) {
      const pending = ctx.data.pendingSave;
      if (!pending) return ctx.fail();
      try {
        const res = await ctx.workspaceHost.saveStandards(pending, ctx.signal);
        if (!res.ok) return ctx.fail();
        return ctx.ok(res.tomlSnippet, res.syncedToDisk);
      } catch {
        return ctx.fail();
      }
    },
    async hydrateStore(_input, ctx) {
      try {
        const res = await ctx.workspaceHost.hydrateStore(ctx.signal);
        return ctx.ok(
          res.overridesByProject,
          res.customProjects,
          res.renderBoardsByProject,
          res.notes,
          res.sources,
          res.escalations,
        );
      } catch (err) {
        return ctx.fail(
          err instanceof Error ? err.message : 'Could not hydrate studio state.',
        );
      }
    },
    async flushStudioState(_input, ctx) {
      const overrides = ctx.data.pendingOverrides;
      const customProjects = ctx.data.pendingCustomProjects;
      const renderBoards = ctx.data.pendingRenderBoards;
      if (!overrides || !customProjects || !renderBoards) return ctx.ok();
      try {
        await ctx.workspaceHost.flushStudioState(
          { overrides, customProjects, renderBoards },
          ctx.signal,
        );
        return ctx.ok();
      } catch (err) {
        return ctx.fail(
          err instanceof Error ? err.message : 'Could not save studio state.',
        );
      }
    },
    async persistNotes(input, ctx) {
      try {
        await ctx.workspaceHost.persistNotes(input.callId, input.notes, ctx.signal);
        return ctx.ok(input.callId);
      } catch (err) {
        return ctx.fail(
          input.callId,
          err instanceof Error ? err.message : 'Could not save notes.',
        );
      }
    },
    async saveDoodle(input, ctx) {
      try {
        const saved = await ctx.workspaceHost.saveDoodle(input, ctx.signal);
        return ctx.ok(input.callId, saved);
      } catch (err) {
        return ctx.fail(
          input.callId,
          err instanceof Error ? err.message : 'Could not save doodle source.',
        );
      }
    },
    async saveEscalation(input, ctx) {
      try {
        const saved = await ctx.workspaceHost.saveEscalation(input, ctx.signal);
        return ctx.ok(input.callId, saved);
      } catch (err) {
        return ctx.fail(
          input.callId,
          err instanceof Error ? err.message : 'Could not save refinement.',
        );
      }
    },
    async copyText(input, ctx) {
      try {
        await ctx.workspaceHost.copyText(input.text);
        return ctx.ok();
      } catch {
        return ctx.fail();
      }
    },
  },
  resources: {
    appearanceSync(key, ctx) {
      return ctx.workspaceHost.syncAppearance(key, (theme, density) => {
        if (!ctx.signal.aborted) {
          ctx.emit.hydrated(theme, density);
        }
      });
    },
  },
});
