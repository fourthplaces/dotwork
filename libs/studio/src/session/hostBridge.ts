// Read-only outbound host bridge for DotworkStudio.
// Subscribes to committed StudioRuntime state transitions and projects them out to outer host
// callbacks (`onSelectionContext`, `onRightTabChange`, `onDirty`, `onTriggersChange`,
// `onSelectTrigger`, `recordRecentEdit`). Zero `dispatch` calls, zero state mutation.

import type { DotworkState } from '../app/state.ts';
import type { RightPanelTab } from '../domains/workspace/state.ts';
import { selectInspectorSections, selectSelectedEntity } from '../app/selectors.ts';
import { resolvePcNodeByRuntimeId } from './pcLayerTree.ts';
import type { StudioRecentEdit, StudioTrigger } from './types.ts';

export type HostSelectionContext = {
  label: string;
  data: {
    sessionId: string | null;
    rev: number;
    entityId: string;
    name: string;
    parentId: string | null;
    sourceFile: string | null;
    sourceId: string | null;
    componentName: string | null;
    doodleCount: number;
  } | null;
};

export type HostBridgeCallbacks = {
  getSessionId?: () => string | null;
  getProjectId?: () => string;
  onSelectionContext?: (ctx: HostSelectionContext) => void;
  onRightTabChange?: (tab: RightPanelTab) => void;
  onDirty?: () => void;
  onTriggersChange?: (triggers: StudioTrigger[]) => void;
  onSelectTrigger?: (triggerId: string) => void;
  recordRecentEdit?: (entry: Omit<StudioRecentEdit, 'at'>) => void;
};

export function createHostBridgeObserver(
  initial: DotworkState,
  callbacks: HostBridgeCallbacks,
): (state: DotworkState) => void {
  // @wall-allow-block: derived-memo
  let lastSelectionKey = '';
  let lastTriggersKey = '';
  let lastActiveCanvas: string | null = null;
  let lastRightTab: RightPanelTab = initial.workspace.rightPanelTab;
  let lastControlVals = new Map<string, unknown>();
  let lastActiveVariantSig = '';
  let lastPlaytest: DotworkState['stage']['playtest'] | undefined = undefined;
  let lastCanvases: DotworkState['stage']['canvases'] | null = null;
  let lastInspectorSections: ReturnType<typeof selectInspectorSections> | null = null;
  let lastInspectorStage: DotworkState['stage'] | null = null;
  let lastInspectorSelection: DotworkState['selection'] | null = null;
  let lastInspectorPcTree: DotworkState['session']['pcTree'] | undefined = undefined;
  let lastSnapProjectId = callbacks.getProjectId?.() ?? initial.workspace.openProjectId ?? '';
  let lastSnap = lastSnapProjectId
    ? initial.stage.renderBoardsByProject[lastSnapProjectId]
    : undefined;
  let sawInitialSnap = lastSnap !== undefined;

  return (state: DotworkState) => {
    const selId = state.selection.entityId;
    const selKey = selId
      ? `${selId}|${state.session.activePcPath ?? ''}|${state.stage.sceneIndex}|${state.session.previewRevision}|${state.session.doodleStrokes.length}`
      : '';
    if (selKey !== lastSelectionKey) {
      lastSelectionKey = selKey;
      const entity = selId ? selectSelectedEntity(state) : null;
      const pcNode = entity
        ? resolvePcNodeByRuntimeId(state.session.pcTree, entity.id, state.stage.sceneIndex)
        : null;
      callbacks.onSelectionContext?.(
        entity
          ? {
              label: entity.name || entity.id,
              data: {
                sessionId: callbacks.getSessionId?.() ?? null,
                rev: state.session.previewRevision,
                entityId: entity.id,
                name: entity.name,
                parentId: entity.parentId ?? null,
                sourceFile: state.session.activePcPath ?? null,
                sourceId: pcNode?.sourceId ?? null,
                componentName: pcNode?.componentRef ?? null,
                doodleCount: state.session.doodleStrokes.length,
              },
            }
          : { label: '', data: null },
      );
    }

    if (state.workspace.rightPanelTab !== lastRightTab) {
      lastRightTab = state.workspace.rightPanelTab;
      callbacks.onRightTabChange?.(lastRightTab);
    }

    const playtestChanged = state.stage.playtest !== lastPlaytest;
    if (playtestChanged) {
      const activeVariants = (state.stage.playtest?.variants ?? [])
        .filter((v) => v.active)
        .map((v) => v.label);
      const variantSig = activeVariants.join(' + ');
      if (lastActiveVariantSig && variantSig !== lastActiveVariantSig && variantSig) {
        callbacks.recordRecentEdit?.({ kind: 'variant', target: variantSig });
      }
      lastActiveVariantSig = variantSig;
    }

    const inspectorSelectionChanged =
      !lastInspectorSelection ||
      state.selection.entityId !== lastInspectorSelection.entityId ||
      state.selection.focusedEntityId !== lastInspectorSelection.focusedEntityId ||
      state.selection.entityIds !== lastInspectorSelection.entityIds ||
      state.selection.selectedRef !== lastInspectorSelection.selectedRef ||
      state.selection.scopeStack !== lastInspectorSelection.scopeStack;

    if (
      state.stage !== lastInspectorStage ||
      inspectorSelectionChanged ||
      state.session.pcTree !== lastInspectorPcTree
    ) {
      lastInspectorStage = state.stage;
      lastInspectorSelection = state.selection;
      lastInspectorPcTree = state.session.pcTree;
      const sections = selectInspectorSections(state);
      if (sections !== lastInspectorSections) {
        lastInspectorSections = sections;
        const nextVals = new Map<string, unknown>();
        for (const sec of sections) {
          for (const ctrl of sec.controls) {
            if ('value' in ctrl) {
              nextVals.set(ctrl.id, ctrl.value);
              if (
                lastControlVals.size > 0 &&
                lastControlVals.has(ctrl.id) &&
                lastControlVals.get(ctrl.id) !== ctrl.value
              ) {
                callbacks.recordRecentEdit?.({ kind: 'dial', target: ctrl.id, value: ctrl.value });
              }
            }
          }
        }
        lastControlVals = nextVals;
      }
    }

    const projId = callbacks.getProjectId?.() ?? state.workspace.openProjectId ?? '';
    const curSnap = projId ? state.stage.renderBoardsByProject[projId] : undefined;
    if (projId !== lastSnapProjectId) {
      lastSnapProjectId = projId;
      lastSnap = curSnap;
      sawInitialSnap = curSnap !== undefined;
    } else if (curSnap && curSnap !== lastSnap) {
      lastSnap = curSnap;
      if (sawInitialSnap) {
        callbacks.onDirty?.();
      } else {
        sawInitialSnap = true;
      }
    }

    if (state.stage.canvases !== lastCanvases || playtestChanged) {
      lastCanvases = state.stage.canvases;
      lastPlaytest = state.stage.playtest;
      const triggers: StudioTrigger[] = [];
      for (const c of state.stage.canvases) {
        triggers.push({ id: c.id, label: c.title || c.id, kind: 'scene' });
      }
      for (const cue of state.stage.playtest?.cues ?? []) {
        triggers.push({ id: cue.id, label: cue.label || cue.id, kind: 'cue' });
      }
      const key = triggers.map((t) => `${t.kind}:${t.id}`).join('|');
      if (key !== lastTriggersKey) {
        lastTriggersKey = key;
        callbacks.onTriggersChange?.(triggers);
      }
    }
    if (state.stage.activeCanvasId && state.stage.activeCanvasId !== lastActiveCanvas) {
      lastActiveCanvas = state.stage.activeCanvasId;
      callbacks.onSelectTrigger?.(state.stage.activeCanvasId);
    }
  };
}
