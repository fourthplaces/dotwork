import type { ProjectDrawerState } from './types.gen.ts';
import {
  defineProjectDrawerPure,
  type DrawerMutation,
  type ProjectDrawerDrawerData,
} from './projectDrawer.gen.ts';

function resolveTargetFromEntries(
  entries: ProjectDrawerDrawerData['pcEntries'],
  path: string,
): string {
  if (!path) return 'any';
  return entries.find((e) => e.path === path)?.target ?? 'any';
}

function applyPcFile(data: ProjectDrawerDrawerData, path: string): void {
  data.activePcPath = path;
  data.activePcTarget = resolveTargetFromEntries(data.pcEntries, path);
  data.activePcIsDom =
    data.activePcTarget !== 'any' &&
    data.activePcTarget !== 'dotwork/brushwork' &&
    data.activePcTarget !== 'dotwork/skin';
  data.pcDraft = data.pcFiles[path] ?? '';
  data.pcDirty = false;
  data.pcDiagnostics = [];
  data.htmlRects = {};
  data.htmlVariants = {};
  data.htmlVariantNames = [];
  data.htmlPatchCount = 0;
}

function canStartSave(data: ProjectDrawerDrawerData): boolean {
  return Boolean(data.activePcPath);
}

function canStartMutation(mutation: DrawerMutation): boolean {
  if (mutation.kind === 'submitNote') {
    return mutation.text.trim().length > 0;
  }
  return true;
}

export const projectDrawerPure = defineProjectDrawerPure({
  drawer: {
    root: {
    sectionSelected(_s, ev, data) {
      data.section = ev.section;
    },
    pcFileSelected(_s, ev, data) {
      applyPcFile(data, ev.path);
    },
    pcDraftEdited(_s, ev, data) {
      data.pcDraft = ev.draft;
      data.pcDirty = ev.draft !== (data.pcFiles[data.activePcPath] ?? '');
    },
    noteEdited(_s, ev, data) {
      data.noteText = ev.text;
    },
    htmlVariantToggled(_s, ev, data) {
      data.htmlVariants = {
        ...data.htmlVariants,
        [ev.name]: !data.htmlVariants[ev.name],
      };
    },
    htmlSurfaceChanged(_s, ev, data) {
      data.htmlSurfaceMounted = ev.mounted;
      if (!ev.mounted) {
        data.htmlRects = {};
      }
    },
    'htmlStage.compiled'(_s, ev, data) {
      data.htmlVariantNames = ev.variantNames;
      data.htmlPatchCount = 0;
      if (ev.diagnostics) {
        data.pcDiagnostics = ev.diagnostics;
      }
    },
    'htmlStage.rectsUpdated'(_s, ev, data) {
      data.htmlRects = ev.rects;
    },
    'syncHtmlVariants.ok'() {},
    'syncHtmlVariants.fail'() {},
  },

  idle: {
    pcSaveRequested(_s, _ev, next, data) {
      if (!canStartSave(data)) return next.stay();
      data.lastError = null;
      return next.saving();
    },
    mutationRequested(_s, ev, next, data) {
      if (!canStartMutation(ev.mutation)) return next.stay();
      data.lastError = null;
      data.pendingMutation = ev.mutation;
      return next.mutating();
    },
  },

  loading: {
    pcSaveRequested(_s, _ev, next, data) {
      if (!canStartSave(data)) return next.stay();
      data.lastError = null;
      return next.saving();
    },
    mutationRequested(_s, ev, next, data) {
      if (!canStartMutation(ev.mutation)) return next.stay();
      data.lastError = null;
      data.pendingMutation = ev.mutation;
      return next.mutating();
    },
    'loadAll.ok'(_s, ev, next, data) {
      data.pendingRefresh = false;
      data.lastError = null;
      if (ev.sources !== null) data.sources = ev.sources;
      if (ev.suggestions !== null) data.suggestions = ev.suggestions;
      if (ev.pcEntries !== null) data.pcEntries = ev.pcEntries;
      if (ev.pcIndex !== null) data.pcIndex = ev.pcIndex;
      if (ev.pcFiles !== null) {
        const prevActiveContent = data.activePcPath ? data.pcFiles[data.activePcPath] : undefined;
        data.pcFiles = ev.pcFiles;
        const keys = Object.keys(ev.pcFiles);
        if (keys.length > 0 && (!data.activePcPath || !(data.activePcPath in ev.pcFiles))) {
          const preferred =
            keys.find((k) => k.endsWith('main.pc')) ??
            keys.find((k) => k.endsWith('.pc')) ??
            keys[0]!;
          data.activePcPath = preferred;
          data.pcDraft = ev.pcFiles[preferred] ?? '';
          data.pcDirty = false;
          data.htmlVariants = {};
          data.htmlStageRevision += 1;
        } else if (data.activePcPath && data.activePcPath in ev.pcFiles) {
          const nextContent = ev.pcFiles[data.activePcPath] ?? '';
          if (!data.pcDirty) {
            data.pcDraft = nextContent;
          }
          if (prevActiveContent !== undefined && prevActiveContent !== nextContent) {
            data.htmlStageRevision += 1;
          }
        }
      }
      data.activePcTarget =
        ev.activePcTarget ?? resolveTargetFromEntries(data.pcEntries, data.activePcPath);
      data.activePcIsDom =
        ev.activePcIsDom ??
        (data.activePcTarget !== 'any' &&
          data.activePcTarget !== 'dotwork/brushwork' &&
          data.activePcTarget !== 'dotwork/skin');
      if (ev.messages !== null) data.messages = ev.messages;
      if (ev.history !== null) {
        data.historyEntries = ev.history.entries;
        data.historyCursor = ev.history.cursor;
        data.canUndo = ev.history.canUndo;
        data.canRedo = ev.history.canRedo;
      }
      return next.ready();
    },
    'loadAll.fail'(_s, ev, next, data) {
      data.pendingRefresh = false;
      data.lastError = ev.msg;
      return next.ready();
    },
  },

  ready: {
    pcSaveRequested(_s, _ev, next, data) {
      if (!canStartSave(data)) return next.stay();
      data.lastError = null;
      return next.saving();
    },
    mutationRequested(_s, ev, next, data) {
      if (!canStartMutation(ev.mutation)) return next.stay();
      data.lastError = null;
      data.pendingMutation = ev.mutation;
      return next.mutating();
    },
  },

  saving: {
    refreshRequested(_s, _ev, data) {
      data.pendingRefresh = true;
    },
    'savePc.ok'(_s, ev, next, data) {
      data.pcFiles = { ...data.pcFiles, [data.activePcPath]: data.pcDraft };
      data.pcDirty = false;
      data.pcDiagnostics = ev.diagnostics;
      data.htmlPatchCount = ev.patchesApplied;
      data.pendingRefresh = false;
      return next.loading();
    },
    'savePc.fail'(_s, ev, next, data) {
      data.lastError = ev.msg;
      if (data.pendingRefresh) {
        data.pendingRefresh = false;
        return next.loading();
      }
      return next.ready();
    },
  },

  mutating: {
    refreshRequested(_s, _ev, data) {
      data.pendingRefresh = true;
    },
    'runMutation.ok'(_s, ev, next, data) {
      data.pendingMutation = null;
      data.pendingRefresh = false;
      if (ev.clearedNote) {
        data.noteText = '';
      }
      if (ev.createdPath) {
        const content = ev.createdContent ?? '';
        data.pcFiles = { ...data.pcFiles, [ev.createdPath]: content };
        data.activePcPath = ev.createdPath;
        // Target stays 'any' until loadAll.ok populates pcEntries so htmlStage does not mount prematurely.
        data.activePcTarget = resolveTargetFromEntries(data.pcEntries, ev.createdPath);
        data.activePcIsDom = false;
        data.pcDraft = content;
        data.pcDirty = false;
        data.pcDiagnostics = ev.createdDiagnostics ?? [];
        data.htmlRects = {};
        data.htmlVariants = {};
        data.htmlVariantNames = [];
        data.htmlPatchCount = 0;
        data.htmlStageRevision += 1;
      }
      return next.loading();
    },
    'runMutation.fail'(_s, ev, next, data) {
      data.pendingMutation = null;
      data.lastError = ev.msg;
      if (data.pendingRefresh) {
        data.pendingRefresh = false;
        return next.loading();
      }
      return next.ready();
    },
  },

  properties: {
    'save clears pcDirty and htmlCompiled resets htmlPatchCount'(_before, after, ev) {
      if (ev.type === 'savePc.ok') {
        return !after.drawerData.pcDirty && after.drawer.state === 'loading';
      }
      if (ev.type === 'htmlStage.compiled') {
        return after.drawerData.htmlPatchCount === 0;
      }
      if (ev.type === 'pcFileSelected') {
        return after.drawerData.activePcPath === ev.path && !after.drawerData.pcDirty;
      }
      return true;
    },
  },
  },

  views: {
    htmlStageKeys(_state, data): readonly string[] {
      if (
        data.section !== 'pc' ||
        !data.htmlSurfaceMounted ||
        !data.activePcPath ||
        !data.activePcIsDom ||
        !data.activePcTarget ||
        data.activePcTarget === 'any'
      ) {
        return [];
      }
      return [`${data.activePcPath}::${data.activePcTarget}::${data.htmlStageRevision}`];
    },

    state(state, data): ProjectDrawerState {
      return {
        section: data.section,
        sources: data.sources,
        suggestions: data.suggestions,
        pcEntries: data.pcEntries,
        pcFiles: data.pcFiles,
        pcIndex: data.pcIndex,
        activePcPath: data.activePcPath,
        pcDraft: data.pcDraft,
        pcDirty: data.pcDirty,
        pcDiagnostics: data.pcDiagnostics,
        messages: data.messages,
        historyEntries: data.historyEntries,
        historyCursor: data.historyCursor,
        canUndo: data.canUndo,
        canRedo: data.canRedo,
        noteText: data.noteText,
        busy: state.state === 'saving' || state.state === 'mutating',
        htmlSurfaceMounted: data.htmlSurfaceMounted,
        htmlRects: data.htmlRects,
        htmlVariants: data.htmlVariants,
        htmlVariantNames: data.htmlVariantNames,
        htmlPatchCount: data.htmlPatchCount,
      };
    },
  },
});
