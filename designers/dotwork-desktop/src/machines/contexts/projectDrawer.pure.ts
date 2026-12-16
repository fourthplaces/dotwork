import { defineProjectDrawerPure } from './projectDrawer.gen.ts';
import type { ProjectDrawerState } from './types.gen.ts';

export const projectDrawerPure = defineProjectDrawerPure({
  ready: {
    sectionSelected(_st, ev, data) {
      data.section = ev.section;
    },
    pcFileSelected(_st, ev, data) {
      data.activePcPath = ev.path;
      data.pcDraft = data.pcFiles[ev.path] ?? '';
      data.pcDirty = false;
    },
    pcDraftEdited(_st, ev, data) {
      data.pcDraft = ev.draft;
      data.pcDirty = true;
    },
    noteEdited(_st, ev, data) {
      data.noteText = ev.text;
    },
    htmlVariantToggled(_st, ev, data) {
      data.htmlVariants = {
        ...data.htmlVariants,
        [ev.name]: !data.htmlVariants[ev.name],
      };
    },
    htmlSurfaceChanged(_st, ev, data) {
      data.htmlSurfaceMounted = ev.mounted;
    },
    busyChanged(_st, ev, data) {
      data.busy = ev.busy;
    },
    loaded(_st, ev, data) {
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
    },
    pcSaved(_st, ev, data) {
      data.pcDiagnostics = ev.diagnostics;
      data.htmlPatchCount += ev.patchesApplied;
      data.pcDirty = false;
    },
    pcCanvasCreated(_st, ev, data) {
      data.activePcPath = ev.path;
      data.pcDraft = ev.content;
      data.pcDirty = false;
      data.pcDiagnostics = ev.diagnostics;
    },
    noteAppended(_st, _ev, data) {
      data.noteText = '';
    },
    htmlCompiled(_st, ev, data) {
      data.htmlVariantNames = ev.variantNames;
      data.htmlPatchCount = 0;
      if (ev.diagnostics !== null) data.pcDiagnostics = ev.diagnostics;
    },
    htmlRectsUpdated(_st, ev, data) {
      data.htmlRects = ev.rects;
    },
    command() {},
    'hostBridge.fact'() {},
    'runCommand.ok'() {},
    'runCommand.fail'() {},
  },
  properties: {
    'save clears pcDirty and htmlCompiled resets htmlPatchCount'(before, after, ev) {
      if (after.data.htmlPatchCount < 0) return false;
      if (ev.type === 'pcSaved' && (after.data.pcDirty || after.data.htmlPatchCount < before.data.htmlPatchCount)) {
        return false;
      }
      if (ev.type === 'htmlCompiled' && after.data.htmlPatchCount !== 0) {
        return false;
      }
      if (ev.type === 'pcFileSelected' && (after.data.pcDirty || after.data.activePcPath !== ev.path)) {
        return false;
      }
      return true;
    },
  },
  views: {
    state(_st, data): ProjectDrawerState {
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
        busy: data.busy,
        htmlSurfaceMounted: data.htmlSurfaceMounted,
        htmlRects: data.htmlRects,
        htmlVariants: data.htmlVariants,
        htmlVariantNames: data.htmlVariantNames,
        htmlPatchCount: data.htmlPatchCount,
      };
    },
  },
});
