// Outbound host bridge engine for DotworkStudio.
// Dispatches ZERO events — strictly projects committed state transitions out to outer host
// callbacks (`onSelectionContext`, `onRightTabChange`, `onDirty`, `onTriggersChange`,
// `onSelectTrigger`), taste/activity edit log, and optional self-host HMR `data-pc-variant` mirror.

import type { EngineCreator } from '@fourthplaces/machine';
import type { DotworkState } from '../app/state.ts';
import type { DotworkEvent } from '../app/events.ts';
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

export type HostBridgeEngineDeps = {
  getSessionId?: () => string | null;
  getProjectId?: () => string;
  enableSelfHostHmr?: boolean;
  onSelectionContext?: (ctx: HostSelectionContext) => void;
  onRightTabChange?: (tab: RightPanelTab) => void;
  onDirty?: () => void;
  onTriggersChange?: (triggers: StudioTrigger[]) => void;
  onSelectTrigger?: (triggerId: string) => void;
  recordRecentEdit?: (entry: Omit<StudioRecentEdit, 'at'>) => void;
};

export const hostBridgeEngine: EngineCreator<DotworkState, DotworkEvent, HostBridgeEngineDeps> = (
  { getState },
  deps,
) => {
  const initial = getState();
  let lastSelectionId: string | null = null;
  let lastTriggersKey = '';
  let lastActiveCanvas: string | null = null;
  let lastRightTab: RightPanelTab = initial.workspace.rightPanelTab;
  let lastControlVals = new Map<string, unknown>();
  let lastActiveVariantSig = '';
  let sawInitialSnap = false;
  let lastDocVariants: DotworkState['stage']['activeDocVariants'] | null = null;
  let lastPlaytest: DotworkState['stage']['playtest'] | undefined = undefined;
  let lastCanvases: DotworkState['stage']['canvases'] | null = null;
  let lastInspectorSections: ReturnType<typeof selectInspectorSections> | null = null;
  let lastInspectorStage: DotworkState['stage'] | null = null;
  let lastInspectorSelection: DotworkState['selection'] | null = null;
  let lastInspectorPcTree: DotworkState['session']['pcTree'] | undefined = undefined;
  const initialProjectId = deps.getProjectId?.() ?? initial.workspace.openProjectId ?? '';
  let lastSnap = initialProjectId
    ? initial.stage.renderBoardsByProject[initialProjectId]
    : undefined;

  const syncSelfHostDomVariants = (state: DotworkState) => {
    if (!deps.enableSelfHostHmr || typeof document === 'undefined') return;
    if (state.stage.activeDocVariants === lastDocVariants) return;
    lastDocVariants = state.stage.activeDocVariants;
    const val = state.stage.activeDocVariants.join(' ');
    if (val) document.documentElement.setAttribute('data-pc-variant', val);
    else document.documentElement.removeAttribute('data-pc-variant');
  };

  syncSelfHostDomVariants(initial);

  return {
    handleEvent(_event, state) {
      syncSelfHostDomVariants(state);

      // 1. Rich selection context callback for outer host / Mothership / embedded agent chrome
      const selId = state.selection.entityId;
      if (selId !== lastSelectionId) {
        lastSelectionId = selId;
        const entity = selId ? selectSelectedEntity(state) : null;
        const pcNode = entity
          ? resolvePcNodeByRuntimeId(state.session.pcTree, entity.id, state.stage.sceneIndex)
          : null;
        deps.onSelectionContext?.(
          entity
            ? {
                label: entity.name || entity.id,
                data: {
                  sessionId: deps.getSessionId?.() ?? null,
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

      // 2. Right panel tab mirror
      if (state.workspace.rightPanelTab !== lastRightTab) {
        lastRightTab = state.workspace.rightPanelTab;
        deps.onRightTabChange?.(lastRightTab);
      }

      // 3. Lightweight manual dial & variant taste/activity feed for AI context
      const playtestChanged = state.stage.playtest !== lastPlaytest;
      if (playtestChanged) {
        const activeVariants = (state.stage.playtest?.variants ?? [])
          .filter((v) => v.active)
          .map((v) => v.label);
        const variantSig = activeVariants.join(' + ');
        if (lastActiveVariantSig && variantSig !== lastActiveVariantSig && variantSig) {
          deps.recordRecentEdit?.({ kind: 'variant', target: variantSig });
        }
        lastActiveVariantSig = variantSig;
      }

      if (
        state.stage !== lastInspectorStage ||
        state.selection !== lastInspectorSelection ||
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
                  deps.recordRecentEdit?.({ kind: 'dial', target: ctrl.id, value: ctrl.value });
                }
              }
            }
          }
          lastControlVals = nextVals;
        }
      }

      // 4. Dirty notification when board snapshot mutates after initial hydration
      const projId = deps.getProjectId?.() ?? state.workspace.openProjectId ?? '';
      const curSnap = projId ? state.stage.renderBoardsByProject[projId] : undefined;
      if (curSnap && curSnap !== lastSnap) {
        lastSnap = curSnap;
        if (sawInitialSnap) {
          deps.onDirty?.();
        } else {
          sawInitialSnap = true;
        }
      }

      // 5. Available scenes/cues & active trigger mirror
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
          deps.onTriggersChange?.(triggers);
        }
      }
      if (state.stage.activeCanvasId && state.stage.activeCanvasId !== lastActiveCanvas) {
        lastActiveCanvas = state.stage.activeCanvasId;
        deps.onSelectTrigger?.(state.stage.activeCanvasId);
      }
    },
    dispose() {
      if (deps.enableSelfHostHmr && typeof document !== 'undefined') {
        document.documentElement.removeAttribute('data-pc-variant');
      }
    },
  };
};
