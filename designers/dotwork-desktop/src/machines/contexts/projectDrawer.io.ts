import type { NodeRect } from '@dotwork/stage-protocol';
import type {
  ConversationMessage,
  PcDiagnostic,
  PcEntrypoint,
  PcIndexSummary,
  ProjectSourceItem,
  StyleSuggestionSet,
} from '../../ProjectMediaPanels.tsx';
import {
  defineProjectDrawerIo,
  type DrawerMutation,
  type LoadedHistory,
  type ProjectDrawerPorts,
} from './projectDrawer.gen.ts';

export interface ProjectDrawerLoadResult {
  readonly sources: readonly ProjectSourceItem[] | null;
  readonly suggestions: StyleSuggestionSet | null;
  readonly pcEntries: readonly PcEntrypoint[] | null;
  readonly pcFiles: Readonly<Record<string, string>> | null;
  readonly pcIndex: PcIndexSummary | null;
  readonly messages: readonly ConversationMessage[] | null;
  readonly history: LoadedHistory | null;
  readonly activePcTarget: string | null;
  readonly activePcIsDom: boolean | null;
}

export interface ProjectDrawerSaveResult {
  readonly diagnostics: readonly PcDiagnostic[];
  readonly patchesApplied: number;
}

export interface ProjectDrawerMutationResult {
  readonly clearedNote: boolean;
  readonly createdPath: string | null;
  readonly createdContent: string | null;
  readonly createdDiagnostics: readonly PcDiagnostic[] | null;
}

export interface ProjectDrawerHostPort {
  loadAll(activePcPath: string, signal: AbortSignal): Promise<ProjectDrawerLoadResult>;
  savePc(
    activePcPath: string,
    draft: string,
    signal: AbortSignal,
  ): Promise<ProjectDrawerSaveResult>;
  runMutation(
    mutation: DrawerMutation,
    signal: AbortSignal,
  ): Promise<ProjectDrawerMutationResult>;
  syncHtmlVariants(variants: Readonly<Record<string, boolean>>): void;
  mountHtmlStage(
    stageKey: string,
    signal: AbortSignal,
    callbacks: {
      readonly onCompiled: (
        variantNames: readonly string[],
        diagnostics: readonly PcDiagnostic[] | null,
      ) => void;
      readonly onRectsUpdated: (rects: Readonly<Record<string, NodeRect>>) => void;
    },
  ): () => void;
}

export interface TypedProjectDrawerPorts extends ProjectDrawerPorts {
  readonly drawerHost: ProjectDrawerHostPort;
}

export const projectDrawerIo = defineProjectDrawerIo<TypedProjectDrawerPorts>({
  effects: {
    async loadAll(_input, ctx) {
      try {
        const res = await ctx.drawerHost.loadAll(ctx.data.activePcPath, ctx.signal);
        return ctx.ok(
          res.sources,
          res.suggestions,
          res.pcEntries,
          res.pcFiles,
          res.pcIndex,
          res.messages,
          res.history,
          res.activePcTarget,
          res.activePcIsDom,
        );
      } catch (err) {
        return ctx.fail(err instanceof Error ? err.message : String(err));
      }
    },

    async savePc(_input, ctx) {
      const savedPath = ctx.data.activePcPath;
      const savedDraft = ctx.data.pcDraft;
      try {
        const res = await ctx.drawerHost.savePc(
          savedPath,
          savedDraft,
          ctx.signal,
        );
        return ctx.ok(savedPath, savedDraft, res.diagnostics, res.patchesApplied);
      } catch (err) {
        return ctx.fail(err instanceof Error ? err.message : String(err));
      }
    },

    async runMutation(_input, ctx) {
      const mutation = ctx.data.pendingMutation;
      if (!mutation) {
        return ctx.ok(false, null, null, null);
      }
      try {
        const res = await ctx.drawerHost.runMutation(mutation, ctx.signal);
        return ctx.ok(
          res.clearedNote,
          res.createdPath,
          res.createdContent,
          res.createdDiagnostics,
        );
      } catch (err) {
        return ctx.fail(err instanceof Error ? err.message : String(err));
      }
    },

    async syncHtmlVariants(_input, ctx) {
      try {
        ctx.drawerHost.syncHtmlVariants(ctx.data.htmlVariants);
        return ctx.ok();
      } catch (err) {
        return ctx.fail(err instanceof Error ? err.message : String(err));
      }
    },
  },

  resources: {
    htmlStage(stageKey, ctx) {
      return ctx.drawerHost.mountHtmlStage(stageKey, ctx.signal, {
        onCompiled: (variantNames, diagnostics) => ctx.emit.compiled(variantNames, diagnostics),
        onRectsUpdated: (rects) => ctx.emit.rectsUpdated(rects),
      });
    },
  },
});
