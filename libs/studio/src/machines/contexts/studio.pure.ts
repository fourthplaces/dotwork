import { defineStudioPure } from './studio.gen.ts';
import type { DotworkState } from './types.gen.ts';

export const studioPure = defineStudioPure({
  workspace: {
    ready: {
      workspaceUpdated(_st, ev, data) {
        data.slice = ev.slice;
      },
      'hostBridge.ready'() {},
    },
  },
  stage: {
    ready: {
      stageUpdated(_st, ev, data) {
        data.slice = ev.slice;
      },
    },
  },
  canvas: {
    ready: {
      canvasUpdated(_st, ev, data) {
        data.slice = ev.slice;
      },
    },
  },
  selection: {
    ready: {
      selectionUpdated(_st, ev, data) {
        data.slice = ev.slice;
      },
    },
  },
  notes: {
    ready: {
      notesUpdated(_st, ev, data) {
        data.slice = ev.slice;
      },
    },
  },
  sources: {
    ready: {
      sourcesUpdated(_st, ev, data) {
        data.slice = ev.slice;
      },
    },
  },
  designer: {
    ready: {
      designerUpdated(_st, ev, data) {
        data.slice = ev.slice;
      },
    },
  },
  store: {
    ready: {
      storeUpdated(_st, ev, data) {
        data.slice = ev.slice;
      },
    },
  },
  modals: {
    ready: {
      modalsUpdated(_st, ev, data) {
        data.slice = ev.slice;
      },
    },
  },
  pipeline: {
    ready: {
      pipelineUpdated(_st, ev, data) {
        data.slice = ev.slice;
      },
    },
  },
  session: {
    ready: {
      sessionUpdated(_st, ev, data) {
        data.slice = ev.slice;
      },
    },
  },
  views: {
    workspaceView: (_st, data) => data.slice,
    stageView: (_st, data) => data.slice,
    canvasView: (_st, data) => data.slice,
    selectionView: (_st, data) => data.slice,
    notesView: (_st, data) => data.slice,
    sourcesView: (_st, data) => data.slice,
    designerView: (_st, data) => data.slice,
    storeView: (_st, data) => data.slice,
    modalsView: (_st, data) => data.slice,
    pipelineView: (_st, data) => data.slice,
    sessionView: (_st, data) => data.slice,
    state(reads): DotworkState {
      return {
        workspace: reads.workspace.data.slice!,
        stage: reads.stage.data.slice!,
        canvas: reads.canvas.data.slice!,
        selection: reads.selection.data.slice!,
        notes: reads.notes.data.slice!,
        sources: reads.sources.data.slice!,
        designer: reads.designer.data.slice!,
        store: reads.store.data.slice!,
        modals: reads.modals.data.slice!,
        pipeline: reads.pipeline.data.slice!,
        session: reads.session.data.slice!,
      };
    },
  },
});
