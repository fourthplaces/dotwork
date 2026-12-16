import {
  defineProjectDrawerIo,
  type DrawerMutation,
  type LoadedHistory,
  type ProjectDrawerPorts,
} from './projectDrawer.gen.ts';
import type {
  ConversationMessage,
  NodeRect,
  PcDiagnostic,
  PcEntrypoint,
  PcIndexSummary,
  ProjectSourceItem,
  StyleSuggestionSet,
} from './types.gen.ts';

export interface ProjectDrawerLoadedData {
  readonly sources: ProjectSourceItem[] | null;
  readonly suggestions: StyleSuggestionSet | null;
  readonly pcEntries: PcEntrypoint[] | null;
  readonly pcFiles: Record<string, string> | null;
  readonly pcIndex: PcIndexSummary | null;
  readonly messages: ConversationMessage[] | null;
  readonly history: LoadedHistory | null;
}

export interface ProjectDrawerMutationResult {
  readonly clearedNote: boolean;
  readonly createdPath: string | null;
  readonly createdContent: string | null;
  readonly createdDiagnostics: PcDiagnostic[] | null;
}

export interface ProjectDrawerHostPort {
  loadAll(signal: AbortSignal): Promise<ProjectDrawerLoadedData>;
  savePc(
    activePcPath: string,
    draft: string,
    signal: AbortSignal,
  ): Promise<{ readonly diagnostics: PcDiagnostic[]; readonly patchesApplied: number }>;
  runMutation(mutation: DrawerMutation, signal: AbortSignal): Promise<ProjectDrawerMutationResult>;
  mountHtmlStage(
    pcPath: string,
    signal: AbortSignal,
    callbacks: {
      onCompiled: (variantNames: string[], diagnostics: PcDiagnostic[] | null) => void;
      onRectsUpdated: (rects: Record<string, NodeRect>) => void;
    },
  ): () => void;
}

export interface ProjectDrawerIoPorts extends ProjectDrawerPorts {
  readonly drawerHost: ProjectDrawerHostPort;
}

export const projectDrawerIo = defineProjectDrawerIo<ProjectDrawerIoPorts>({
  effects: {
    async loadAll(_input, { drawerHost, signal, ok, fail }) {
      try {
        const res = await drawerHost.loadAll(signal);
        return ok(
          res.sources,
          res.suggestions,
          res.pcEntries,
          res.pcFiles,
          res.pcIndex,
          res.messages,
          res.history,
        );
      } catch (err) {
        return fail(err instanceof Error ? err.message : String(err));
      }
    },
    async savePc(_input, { drawerHost, signal, data, ok, fail }) {
      try {
        const res = await drawerHost.savePc(data.activePcPath, data.pcDraft, signal);
        return ok(res.diagnostics, res.patchesApplied);
      } catch (err) {
        return fail(err instanceof Error ? err.message : String(err));
      }
    },
    async runMutation(_input, { drawerHost, signal, data, ok, fail }) {
      if (!data.pendingMutation) return fail('No pending mutation');
      try {
        const res = await drawerHost.runMutation(data.pendingMutation, signal);
        return ok(
          res.clearedNote,
          res.createdPath,
          res.createdContent,
          res.createdDiagnostics,
        );
      } catch (err) {
        return fail(err instanceof Error ? err.message : String(err));
      }
    },
  },
  resources: {
    htmlStage(pcPath, { drawerHost, signal, emit }) {
      return drawerHost.mountHtmlStage(pcPath, signal, {
        onCompiled: (variantNames, diagnostics) => emit.compiled(variantNames, diagnostics),
        onRectsUpdated: (rects) => emit.rectsUpdated(rects),
      });
    },
  },
});
