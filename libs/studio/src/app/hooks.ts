// Typed Studio hooks backed 100% by `.machine` contexts + React 19 `useSyncExternalStore`.
// Zero `DotworkEvent`, zero `useDotwork`, zero `useSend`, zero `dispatch`.
// Only Studio containers import `useStudio`/`useMachineView` (enforced by scripts/check-walls.mjs).

import React, { createContext, useCallback, useContext, useRef, useSyncExternalStore } from 'react';
import { createMachineReactHooks } from '../machines/react.ts';
import type { StudioRuntime } from '../studio/studioRuntime.ts';
import { DEFAULT_WORKSPACE_AI_STANDARDS, type ProjectSummary } from '../domains/workspace/state.ts';
import type { EditingScope } from '../domains/selection/state.ts';
import {
  sameNodeRef,
  selectActiveBranch,
  selectActiveScope,
  selectActiveVariantCombo,
  selectCanRedo,
  selectCanUndo,
  selectEntityRows,
  selectExtraSelectedBoxes,
  selectFocusedEntity,
  selectHighlightedBox,
  selectInspectorSections,
  selectMultiSelectedItems,
  selectNodeDisplayLabel,
  selectPeerSelectionBoxes,
  selectScopedNotes,
  selectSelectedBox,
  selectSelectedRef,
  selectVisiblePins,
} from './selectors.ts';
import type { DotworkState } from './state.ts';
import {
  defaultStageTelemetryBus,
  type StageTelemetrySnapshot,
} from './telemetryBus.ts';

type StudioShellView = ReturnType<StudioRuntime['contexts']['studioShell']['views']['ui']>;
type StudioModalsView = ReturnType<StudioRuntime['contexts']['studioShell']['views']['modalsUi']>;
type StudioSourcesView = ReturnType<StudioRuntime['contexts']['studioShell']['views']['sourcesUi']>;
type StudioStoreView = ReturnType<StudioRuntime['contexts']['studioShell']['views']['storeUi']>;
type CanvasUiView = ReturnType<StudioRuntime['contexts']['canvas']['views']['ui']>;
type SelectionUiView = DotworkState['selection'];
type StageSliceView = DotworkState['stage'];
type SessionSliceView = DotworkState['session'];
type DesignerUiView = Omit<DotworkState['designer'], 'turn'> & {
  readonly turn: ReturnType<StudioRuntime['contexts']['designer']['views']['ui']>['turn'];
};
type NotesSliceView = DotworkState['notes'];
type PipelineUiView = DotworkState['pipeline'];

export const studioMachineHooks = createMachineReactHooks(useSyncExternalStore, { useRef });
export const { useMachineView, useMachineSnapshot, useMachineInspector } = studioMachineHooks;

const StudioRuntimeContext = createContext<StudioRuntime | null>(null);

export function StudioMachineProvider(props: {
  machine: StudioRuntime;
  children: React.ReactNode;
}): React.ReactElement {
  return React.createElement(
    StudioRuntimeContext.Provider,
    { value: props.machine },
    props.children,
  );
}

export function useStudio(): StudioRuntime {
  const studio = useContext(StudioRuntimeContext);
  if (!studio) {
    throw new Error('StudioMachineProvider missing in component tree');
  }
  return studio;
}

function isPlainObject(v: object): boolean {
  const proto = Object.getPrototypeOf(v);
  return proto === Object.prototype || proto === null;
}

export function shallowEqual(a: unknown, b: unknown): boolean {
  if (Object.is(a, b)) return true;
  if (typeof a !== 'object' || a === null || typeof b !== 'object' || b === null) return false;
  if (Array.isArray(a) || Array.isArray(b)) {
    if (!Array.isArray(a) || !Array.isArray(b) || a.length !== b.length) return false;
    for (let i = 0; i < a.length; i += 1) {
      if (!Object.is(a[i], b[i])) return false;
    }
    return true;
  }
  if (!isPlainObject(a) || !isPlainObject(b) || Object.getPrototypeOf(a) !== Object.getPrototypeOf(b)) {
    return false;
  }
  const ka = Object.keys(a as Record<string, unknown>);
  const kb = Object.keys(b as Record<string, unknown>);
  if (ka.length !== kb.length) return false;
  for (const k of ka) {
    if (
      !Object.prototype.hasOwnProperty.call(b, k) ||
      !Object.is((a as Record<string, unknown>)[k], (b as Record<string, unknown>)[k])
    ) {
      return false;
    }
  }
  return true;
}

export function useStageTelemetry(): StageTelemetrySnapshot {
  const studio = useContext(StudioRuntimeContext);
  const bus = studio?.telemetry ?? defaultStageTelemetryBus;
  return useSyncExternalStore(bus.subscribe, bus.getSnapshot, bus.getSnapshot);
}

// ── Per-context Tinkertank `useMachineView` selector hooks ─────────────────────────────
// Subscribe ONLY to the specific `.machine` context view that owns the slice, avoiding
// full `MachineGroup` fan-out on unrelated high-frequency commits (e.g. 120fps canvas pan).

export function useStudioShellView(): StudioShellView;
export function useStudioShellView<T>(select: (view: StudioShellView) => T): T;
export function useStudioShellView<T = StudioShellView>(
  select?: (view: StudioShellView) => T,
): T {
  const studio = useStudio();
  return select
    ? useMachineView(studio.contexts.studioShell, 'ui', select)
    : (useMachineView(studio.contexts.studioShell, 'ui') as unknown as T);
}

export function useModalsView(): StudioModalsView;
export function useModalsView<T>(select: (view: StudioModalsView) => T): T;
export function useModalsView<T = StudioModalsView>(
  select?: (view: StudioModalsView) => T,
): T {
  const studio = useStudio();
  return select
    ? useMachineView(studio.contexts.studioShell, 'modalsUi', select)
    : (useMachineView(studio.contexts.studioShell, 'modalsUi') as unknown as T);
}

export function useSourcesView(): StudioSourcesView;
export function useSourcesView<T>(select: (view: StudioSourcesView) => T): T;
export function useSourcesView<T = StudioSourcesView>(
  select?: (view: StudioSourcesView) => T,
): T {
  const studio = useStudio();
  return select
    ? useMachineView(studio.contexts.studioShell, 'sourcesUi', select)
    : (useMachineView(studio.contexts.studioShell, 'sourcesUi') as unknown as T);
}

export function useStoreView(): StudioStoreView;
export function useStoreView<T>(select: (view: StudioStoreView) => T): T;
export function useStoreView<T = StudioStoreView>(
  select?: (view: StudioStoreView) => T,
): T {
  const studio = useStudio();
  return select
    ? useMachineView(studio.contexts.studioShell, 'storeUi', select)
    : (useMachineView(studio.contexts.studioShell, 'storeUi') as unknown as T);
}

export function useCanvasView(): CanvasUiView;
export function useCanvasView<T>(select: (view: CanvasUiView) => T): T;
export function useCanvasView<T = CanvasUiView>(
  select?: (view: CanvasUiView) => T,
): T {
  const studio = useStudio();
  return select
    ? useMachineView(studio.contexts.canvas, 'ui', select)
    : (useMachineView(studio.contexts.canvas, 'ui') as unknown as T);
}

export function useSelectionView(): SelectionUiView;
export function useSelectionView<T>(select: (view: SelectionUiView) => T): T;
export function useSelectionView<T = SelectionUiView>(
  select?: (view: SelectionUiView) => T,
): T {
  const studio = useStudio();
  return select
    ? useMachineView(studio.contexts.selection, 'ui', (v) =>
        select(v as unknown as SelectionUiView),
      )
    : (useMachineView(studio.contexts.selection, 'ui') as unknown as T);
}

export function useStageSlice(): StageSliceView;
export function useStageSlice<T>(select: (view: StageSliceView) => T): T;
export function useStageSlice<T = StageSliceView>(
  select?: (view: StageSliceView) => T,
): T {
  const studio = useStudio();
  return select
    ? useMachineView(studio.contexts.stage, 'slice', (v) =>
        select(v as unknown as StageSliceView),
      )
    : (useMachineView(studio.contexts.stage, 'slice') as unknown as T);
}

export function useSessionSlice(): SessionSliceView;
export function useSessionSlice<T>(select: (view: SessionSliceView) => T): T;
export function useSessionSlice<T = SessionSliceView>(
  select?: (view: SessionSliceView) => T,
): T {
  const studio = useStudio();
  return select
    ? useMachineView(studio.contexts.session, 'slice', (v) =>
        select(v as unknown as SessionSliceView),
      )
    : (useMachineView(studio.contexts.session, 'slice') as unknown as T);
}

export function useDesignerView(): DesignerUiView;
export function useDesignerView<T>(select: (view: DesignerUiView) => T): T;
export function useDesignerView<T = DesignerUiView>(
  select?: (view: DesignerUiView) => T,
): T {
  const studio = useStudio();
  return select
    ? useMachineView(studio.contexts.designer, 'ui', (v) =>
        select(v as unknown as DesignerUiView),
      )
    : (useMachineView(studio.contexts.designer, 'ui') as unknown as T);
}

export function useNotesSlice(): NotesSliceView;
export function useNotesSlice<T>(select: (view: NotesSliceView) => T): T;
export function useNotesSlice<T = NotesSliceView>(
  select?: (view: NotesSliceView) => T,
): T {
  const studio = useStudio();
  return select
    ? useMachineView(studio.contexts.notes, 'slice', (v) =>
        select(v as unknown as NotesSliceView),
      )
    : (useMachineView(studio.contexts.notes, 'slice') as unknown as T);
}

export function usePipelineView(): PipelineUiView;
export function usePipelineView<T>(select: (view: PipelineUiView) => T): T;
export function usePipelineView<T = PipelineUiView>(
  select?: (view: PipelineUiView) => T,
): T {
  const studio = useStudio();
  return select
    ? useMachineView(studio.contexts.pipeline, 'ui', (v) =>
        select(v as unknown as PipelineUiView),
      )
    : (useMachineView(studio.contexts.pipeline, 'ui') as unknown as T);
}

// ── Derived per-context & scoped multi-context Tinkertank hooks ────────────────────────
// Each hook subscribes ONLY to the specific `.machine` context(s) it reads — never to the
// whole `MachineGroup` — so high-frequency commits (e.g. 120Hz canvas pan) stay isolated.

type StudioViewContextKey =
  | 'studioShell'
  | 'stage'
  | 'session'
  | 'selection'
  | 'canvas'
  | 'notes'
  | 'designer'
  | 'pipeline';

function useScopedContextsSelector<T>(
  deps: readonly StudioViewContextKey[],
  select: (state: DotworkState) => T,
  same: (a: T, b: T) => boolean = shallowEqual,
): T {
  const studio = useStudio();
  const selectRef = useRef(select);
  selectRef.current = select;
  const sameRef = useRef(same);
  sameRef.current = same;
  const depsRef = useRef(deps);
  depsRef.current = deps;
  const cachedRef = useRef<{ hasValue: boolean; value: T }>({
    hasValue: false,
    value: undefined as T,
  });

  const depsKey = deps.join(',');
  const subscribe = useCallback(
    (onStoreChange: () => void) => {
      const unsubs = depsRef.current.map((key) =>
        studio.contexts[key].subscribe(() => onStoreChange()),
      );
      return () => {
        for (const unsub of unsubs) unsub();
      };
    },
    [studio, depsKey],
  );
  const getSnapshot = useCallback(() => {
    const next = selectRef.current(studio.getState());
    if (cachedRef.current.hasValue && sameRef.current(cachedRef.current.value, next)) {
      return cachedRef.current.value;
    }
    cachedRef.current = { hasValue: true, value: next };
    return next;
  }, [studio]);

  return useSyncExternalStore(subscribe, getSnapshot, getSnapshot);
}

export function useActiveProject(): ProjectSummary | null {
  return useStudioShellView((v) =>
    v.openProjectId
      ? ((v.projects.find((p) => p.id === v.openProjectId) ?? null) as ProjectSummary | null)
      : null,
  );
}

export function useAiStandardsView(): DotworkState['workspace']['aiStandards'] {
  return useStudioShellView((v) => ({
    config: v.aiStandardsConfig ?? DEFAULT_WORKSPACE_AI_STANDARDS,
    tomlSnippet: v.aiStandardsToml,
    saving: v.aiStandardsSaving,
    syncedToDisk: v.aiStandardsSynced,
  }));
}

export function useDesignerTurn(): DotworkState['designer']['turn'] {
  return useDesignerView((v) =>
    v.turn.status !== 'idle' && v.turn.callId && v.turn.projectId
      ? {
          callId: v.turn.callId,
          projectId: v.turn.projectId,
          targetEntityId: v.turn.targetEntityId,
          pinId: v.turn.pinId,
          phase: v.turn.phase ?? 'drafting',
        }
      : null,
  );
}

export function useActiveComponentScope(): EditingScope | null {
  return useSelectionView((v) => {
    const stack = v.scopeStack;
    const top = stack.length > 0 ? stack[stack.length - 1] : null;
    return top?.kind === 'component' ? (top as EditingScope) : null;
  });
}

const DEPS_BRANCH: readonly StudioViewContextKey[] = ['studioShell', 'stage', 'session'];
const DEPS_ENTITIES: readonly StudioViewContextKey[] = ['studioShell', 'stage', 'session', 'selection'];
const DEPS_NOTES: readonly StudioViewContextKey[] = ['studioShell', 'stage', 'session', 'notes'];
const DEPS_SCOPE: readonly StudioViewContextKey[] = [
  'studioShell',
  'stage',
  'session',
  'selection',
  'notes',
];
const DEPS_BOXES: readonly StudioViewContextKey[] = [
  'studioShell',
  'stage',
  'session',
  'selection',
  'canvas',
];
const DEPS_PEERS: readonly StudioViewContextKey[] = ['studioShell', 'stage', 'session', 'canvas'];

export function useActiveBranch() {
  return useScopedContextsSelector(DEPS_BRANCH, selectActiveBranch);
}

export function useCanUndo() {
  return useScopedContextsSelector(DEPS_BRANCH, selectCanUndo);
}

export function useCanRedo() {
  return useScopedContextsSelector(DEPS_BRANCH, selectCanRedo);
}

export function useEntityRows() {
  return useScopedContextsSelector(DEPS_ENTITIES, selectEntityRows);
}

export function useFocusedEntity() {
  return useScopedContextsSelector(DEPS_ENTITIES, selectFocusedEntity);
}

export function useActiveScope() {
  return useScopedContextsSelector(DEPS_SCOPE, selectActiveScope);
}

export function useScopedNotes() {
  return useScopedContextsSelector(DEPS_SCOPE, selectScopedNotes);
}

export function useVisiblePins() {
  return useScopedContextsSelector(DEPS_NOTES, selectVisiblePins);
}

export function useSelectedBox() {
  return useScopedContextsSelector(DEPS_BOXES, selectSelectedBox);
}

export function useExtraSelectedBoxes() {
  return useScopedContextsSelector(DEPS_BOXES, selectExtraSelectedBoxes);
}

export function useHighlightedBox() {
  return useScopedContextsSelector(DEPS_BOXES, selectHighlightedBox);
}

export function useSelectedRef() {
  return useScopedContextsSelector(DEPS_BOXES, selectSelectedRef, sameNodeRef);
}

export function usePeerSelectionBoxes() {
  return useScopedContextsSelector(DEPS_PEERS, selectPeerSelectionBoxes);
}

export function useInspectorSections() {
  return useScopedContextsSelector(DEPS_ENTITIES, selectInspectorSections);
}

export function useMultiSelectedItems() {
  return useScopedContextsSelector(DEPS_ENTITIES, selectMultiSelectedItems);
}

export function useActiveVariantCombo() {
  return useScopedContextsSelector(DEPS_ENTITIES, selectActiveVariantCombo);
}

export function useSelectedNodeDisplayLabel(): string | null {
  return useScopedContextsSelector(DEPS_ENTITIES, (s) =>
    selectNodeDisplayLabel(s, s.selection.entityId),
  );
}

export function useNodeDisplayLabel(targetId: string | null | undefined): string | null {
  return useScopedContextsSelector(DEPS_ENTITIES, (s) => selectNodeDisplayLabel(s, targetId));
}
