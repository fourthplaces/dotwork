import { defineProjectDrawerPure, type ProjectDrawerDrawerData } from './projectDrawer.gen.ts';
import type { ProjectDrawerState } from './types.gen.ts';

function applySection(data: ProjectDrawerDrawerData, section: 'sources' | 'pc' | 'log'): void {
  data.section = section;
}

function applyPcFile(data: ProjectDrawerDrawerData, path: string): void {
  data.activePcPath = path;
  data.pcDraft = data.pcFiles[path] ?? '';
  data.pcDirty = false;
}

function applyVariantToggle(data: ProjectDrawerDrawerData, name: string): void {
  data.htmlVariants = {
    ...data.htmlVariants,
    [name]: !data.htmlVariants[name],
  };
}

function applyHtmlCompiled(
  data: ProjectDrawerDrawerData,
  variantNames: readonly string[],
  diagnostics: readonly ProjectDrawerDrawerData['pcDiagnostics'][number][] | null,
): void {
  data.htmlVariantNames = variantNames.slice();
  data.htmlPatchCount = 0;
  if (diagnostics !== null) data.pcDiagnostics = diagnostics.slice();
}

export const projectDrawerPure = defineProjectDrawerPure({
  loading: {
    sectionSelected: (_st, ev, data) => applySection(data, ev.section),
    pcFileSelected: (_st, ev, data) => applyPcFile(data, ev.path),
    pcDraftEdited(_st, ev, data) {
      data.pcDraft = ev.draft;
      data.pcDirty = true;
    },
    noteEdited(_st, ev, data) {
      data.noteText = ev.text;
    },
    htmlVariantToggled: (_st, ev, data) => applyVariantToggle(data, ev.name),
    htmlSurfaceChanged(_st, ev, data) {
      data.htmlSurfaceMounted = ev.mounted;
    },
    refreshRequested: (_st, _ev, next) => next.loading(),
    'htmlStage.compiled': (_st, ev, data) => applyHtmlCompiled(data, ev.variantNames, ev.diagnostics),
    'htmlStage.rectsUpdated'(_st, ev, data) {
      data.htmlRects = ev.rects;
    },
    'loadAll.ok'(_st, ev, next, data) {
      if (ev.sources !== null) data.sources = ev.sources;
      if (ev.suggestions !== null) data.suggestions = ev.suggestions;
      if (ev.pcEntries !== null && ev.pcFiles !== null) {
        data.pcEntries = ev.pcEntries;
        data.pcFiles = ev.pcFiles;
        data.pcIndex = ev.pcIndex;
        const keys = Object.keys(ev.pcFiles);
        if (keys.length > 0 && (!data.activePcPath || !(data.activePcPath in ev.pcFiles))) {
          const preferred = ev.pcEntries.find((e) => e.active)?.path ?? keys[0]!;
          data.activePcPath = preferred;
          data.pcDraft = ev.pcFiles[preferred] ?? '';
          data.pcDirty = false;
        }
      }
      if (ev.messages !== null) data.messages = ev.messages;
      if (ev.history !== null) {
        data.historyEntries = ev.history.entries;
        data.historyCursor = ev.history.cursor;
        data.canUndo = ev.history.canUndo;
        data.canRedo = ev.history.canRedo;
      }
      return next.ready();
    },
    'loadAll.fail': (_st, _ev, next) => next.ready(),
  },
  ready: {
    sectionSelected: (_st, ev, data) => applySection(data, ev.section),
    pcFileSelected: (_st, ev, data) => applyPcFile(data, ev.path),
    pcDraftEdited(_st, ev, data) {
      data.pcDraft = ev.draft;
      data.pcDirty = true;
    },
    noteEdited(_st, ev, data) {
      data.noteText = ev.text;
    },
    htmlVariantToggled: (_st, ev, data) => applyVariantToggle(data, ev.name),
    htmlSurfaceChanged(_st, ev, data) {
      data.htmlSurfaceMounted = ev.mounted;
    },
    refreshRequested: (_st, _ev, next) => next.loading(),
    pcSaveRequested(_st, _ev, next, data) {
      return data.activePcPath ? next.saving() : next.stay();
    },
    mutationRequested(_st, ev, next, data) {
      if (ev.mutation.kind === 'submitNote' && !ev.mutation.text.trim()) {
        return next.stay();
      }
      data.pendingMutation = ev.mutation;
      return next.mutating();
    },
    'htmlStage.compiled': (_st, ev, data) => applyHtmlCompiled(data, ev.variantNames, ev.diagnostics),
    'htmlStage.rectsUpdated'(_st, ev, data) {
      data.htmlRects = ev.rects;
    },
  },
  saving: {
    sectionSelected: (_st, ev, data) => applySection(data, ev.section),
    noteEdited(_st, ev, data) {
      data.noteText = ev.text;
    },
    htmlVariantToggled: (_st, ev, data) => applyVariantToggle(data, ev.name),
    htmlSurfaceChanged(_st, ev, data) {
      data.htmlSurfaceMounted = ev.mounted;
    },
    'htmlStage.compiled': (_st, ev, data) => applyHtmlCompiled(data, ev.variantNames, ev.diagnostics),
    'htmlStage.rectsUpdated'(_st, ev, data) {
      data.htmlRects = ev.rects;
    },
    'savePc.ok'(_st, ev, next, data) {
      data.pcDiagnostics = ev.diagnostics;
      data.htmlPatchCount += ev.patchesApplied;
      data.pcDirty = false;
      return next.loading();
    },
    'savePc.fail': (_st, _ev, next) => next.ready(),
  },
  mutating: {
    sectionSelected: (_st, ev, data) => applySection(data, ev.section),
    htmlVariantToggled: (_st, ev, data) => applyVariantToggle(data, ev.name),
    htmlSurfaceChanged(_st, ev, data) {
      data.htmlSurfaceMounted = ev.mounted;
    },
    'htmlStage.compiled': (_st, ev, data) => applyHtmlCompiled(data, ev.variantNames, ev.diagnostics),
    'htmlStage.rectsUpdated'(_st, ev, data) {
      data.htmlRects = ev.rects;
    },
    'runMutation.ok'(_st, ev, next, data) {
      data.pendingMutation = null;
      if (ev.clearedNote) data.noteText = '';
      if (ev.createdPath !== null) {
        data.activePcPath = ev.createdPath;
        data.pcDraft = ev.createdContent ?? '';
        data.pcDirty = false;
        if (ev.createdDiagnostics !== null) data.pcDiagnostics = ev.createdDiagnostics;
      }
      return next.loading();
    },
    'runMutation.fail'(_st, _ev, next, data) {
      data.pendingMutation = null;
      return next.ready();
    },
  },
  properties: {
    'save clears pcDirty and htmlCompiled resets htmlPatchCount'(before, after, ev) {
      if (after.data.htmlPatchCount < 0) return false;
      if (ev.type === 'savePc.ok' && (after.data.pcDirty || after.data.htmlPatchCount < before.data.htmlPatchCount)) {
        return false;
      }
      if (ev.type === 'htmlStage.compiled' && after.data.htmlPatchCount !== 0) {
        return false;
      }
      if (
        ev.type === 'pcFileSelected' &&
        (before.drawer.state === 'loading' || before.drawer.state === 'ready') &&
        (after.data.pcDirty || after.data.activePcPath !== ev.path)
      ) {
        return false;
      }
      return true;
    },
  },
  views: {
    htmlStageKeys(_st, data): string[] {
      if (data.section !== 'pc' || !data.htmlSurfaceMounted || !data.activePcPath) {
        return [];
      }
      return [data.activePcPath];
    },
    state(st, data): ProjectDrawerState {
      return {
        section: data.section,
        sources: data.sources.slice(),
        suggestions: data.suggestions,
        pcEntries: data.pcEntries.slice(),
        pcFiles: { ...data.pcFiles },
        pcIndex: data.pcIndex,
        activePcPath: data.activePcPath,
        pcDraft: data.pcDraft,
        pcDirty: data.pcDirty,
        pcDiagnostics: data.pcDiagnostics.slice(),
        messages: data.messages.slice(),
        historyEntries: data.historyEntries.slice(),
        historyCursor: data.historyCursor,
        canUndo: data.canUndo,
        canRedo: data.canRedo,
        noteText: data.noteText,
        busy: st.state === 'saving' || st.state === 'mutating',
        htmlSurfaceMounted: data.htmlSurfaceMounted,
        htmlRects: { ...data.htmlRects },
        htmlVariants: { ...data.htmlVariants },
        htmlVariantNames: data.htmlVariantNames.slice(),
        htmlPatchCount: data.htmlPatchCount,
      };
    },
  },
});
