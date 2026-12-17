import {
  defineStagePure,
  type StageBoardData,
  type StageSnapshot,
} from './stage.gen.ts';
import type {
  AiHostPatchProposal,
  Box,
  DesignerPatch,
  FilteredAiHostCommand,
  HeldAiParamEntry,
  InspectorControlValue,
  InspectorSection,
  NodeRect,
  PersistedBoardSnapshot,
  ProjectOverrides,
  RuntimePaintingMap,
  StageProjectRef,
} from './types.gen.ts';
import type { StageMutationPatch, StageMutationSlice } from '../../domains/stage/stageLogic.ts';

export interface StageKernel {
  readonly hydrateStores: (
    prevOverrides: Record<string, ProjectOverrides>,
    prevBoards: Record<string, PersistedBoardSnapshot>,
    incomingOverrides: Record<string, ProjectOverrides>,
    incomingBoards: Record<string, PersistedBoardSnapshot> | null | undefined,
    purgeProjectId: string | null,
  ) => {
    readonly overridesByProject: Record<string, ProjectOverrides>;
    readonly renderBoardsByProject: Record<string, PersistedBoardSnapshot>;
  };
  readonly ensureOverrides: (
    map: Record<string, ProjectOverrides>,
    projectId: string,
    proj: StageProjectRef | null,
  ) => { readonly nextMap: Record<string, ProjectOverrides>; readonly overrides: ProjectOverrides };
  readonly purgeSessionOverrides: (
    map: Record<string, ProjectOverrides>,
    projectId: string | null | undefined,
  ) => Record<string, ProjectOverrides>;
  readonly applyVariationPick: (
    overridesByProject: Record<string, ProjectOverrides>,
    projectId: string,
    proj: StageProjectRef | null,
    choiceId: string,
    choiceUrl: string | null,
    choiceLabel: string | null,
    isSessionDoc: boolean,
  ) => {
    readonly overridesByProject: Record<string, ProjectOverrides>;
    readonly switchedBranch: { readonly label: string; readonly baseKind: 'crafted' | 'auto-image' } | null;
  };
  readonly remapRects: (
    rects: Record<string, Box>,
    nodeRects: Record<string, NodeRect>,
    idRemap: Record<string, string>,
  ) => { readonly rects: Record<string, Box>; readonly nodeRects: Record<string, NodeRect> };
  readonly applyVariantSave: (
    st: StageMutationSlice,
    projectId: string | null,
    proj: StageProjectRef | null,
    labelRaw: string | null,
    evId: string,
    evAt: string,
    isSessionDoc: boolean,
  ) => StageMutationPatch | null;
  readonly applyVariantRename: (
    st: StageMutationSlice,
    projectId: string | null,
    proj: StageProjectRef | null,
    variantId: string,
    labelRaw: string,
    evId: string,
    evAt: string,
    isSessionDoc: boolean,
  ) => StageMutationPatch | null;
  readonly applyVariantRemove: (
    st: StageMutationSlice,
    projectId: string | null,
    proj: StageProjectRef | null,
    variantId: string,
    evId: string,
    evAt: string,
    isSessionDoc: boolean,
  ) => StageMutationPatch | null;
  readonly applyEntityVisibilityToggle: (
    st: StageMutationSlice,
    projectId: string | null,
    proj: StageProjectRef | null,
    entityId: string,
    evId: string,
    evAt: string,
    isSessionDoc: boolean,
  ) => StageMutationPatch | null;
  readonly applyEntityDelete: (
    st: StageMutationSlice,
    projectId: string | null,
    proj: StageProjectRef | null,
    entityId: string,
    evId: string,
    evAt: string,
    isSessionDoc: boolean,
  ) => StageMutationPatch | null;
  readonly applyLayerDepthAdjust: (
    st: StageMutationSlice,
    projectId: string | null,
    openProjectId: string | null,
    proj: StageProjectRef | null,
    layerId: string,
    depth: number,
    evId: string,
    evAt: string,
    isSessionDoc: boolean,
  ) => StageMutationPatch | null;
  readonly applyInspectorControlChange: (
    st: StageMutationSlice,
    projectId: string | null,
    proj: StageProjectRef | null,
    ev: {
      readonly targetId: string | null;
      readonly controlId: string;
      readonly value: InspectorControlValue;
      readonly coalesceKey: string | null;
      readonly gesturePhase: 'start' | 'update' | 'end' | 'cancel' | null;
      readonly id: string;
      readonly at: string;
    },
    isSessionDoc: boolean,
  ) => StageMutationPatch | null;
  readonly applyDesignerPatch: (
    st: StageMutationSlice,
    projectId: string,
    proj: StageProjectRef | null,
    patch: DesignerPatch,
    paintings: RuntimePaintingMap | null,
    evId: string,
    evAt: string,
    isSessionDoc: boolean,
  ) => StageMutationPatch | null;
  readonly applyLocalHistory: (
    st: StageMutationSlice,
    projectId: string | null,
    proj: StageProjectRef | null,
    op: 'undo' | 'redo' | 'scrub',
    cursor: number | null,
    isSessionDoc: boolean,
  ) => StageMutationPatch | null;
  readonly filterAiHostPatchByLocks: (
    callId: string,
    hostGeneration: number,
    proposal: AiHostPatchProposal,
    sections: ReadonlyArray<InspectorSection>,
  ) => FilteredAiHostCommand | null;
  readonly filterAiHostPatchWithHold: (
    callId: string,
    projectId: string | null,
    hostGeneration: number,
    proposal: AiHostPatchProposal,
    sections: ReadonlyArray<InspectorSection>,
    draggingControls?: ReadonlyArray<string>,
    hydrateBaseline?: PersistedBoardSnapshot | null,
  ) => {
    readonly cmd: FilteredAiHostCommand | null;
    readonly held: ReadonlyArray<HeldAiParamEntry>;
  };
  readonly reconcile: <T>(prev: T, next: T) => T;
  readonly reconcileKeyed: <T>(
    prev: ReadonlyArray<T>,
    next: ReadonlyArray<T>,
    keyOf: (item: T) => string,
  ) => T[];
}

const EMPTY_PAINTINGS: RuntimePaintingMap = Object.freeze({});

function emptyPaintings(): RuntimePaintingMap {
  return EMPTY_PAINTINGS;
}

function toMutationSlice(data: StageBoardData): StageMutationSlice {
  return {
    sceneIndex: data.sceneIndex,
    baseBook: data.baseBook,
    runtimePaintings: data.runtimePaintings ?? emptyPaintings(),
    overridesByProject: data.overridesByProject,
    hasAuthoring: data.hasAuthoring,
    holdTransformRoute: data.holdTransformRoute,
    pendingHoldTransforms: data.pendingHoldTransforms,
    liveControlOverrides: data.liveControlOverrides,
    liveControlSeq: data.liveControlSeq,
    authoringCanUndo: data.authoringCanUndo,
    authoringCanRedo: data.authoringCanRedo,
    sessionCanUndo: data.sessionCanUndo,
    sessionCanRedo: data.sessionCanRedo,
    sessionHistoryLength: data.sessionHistory.length,
  };
}

function applyMutationPatch(data: StageBoardData, patch: StageMutationPatch | null): void {
  if (!patch) return;
  if (patch.sceneIndex !== undefined) data.sceneIndex = patch.sceneIndex;
  if (patch.runtimePaintings !== undefined) data.runtimePaintings = patch.runtimePaintings;
  if (patch.overridesByProject !== undefined) data.overridesByProject = patch.overridesByProject;
  if (patch.pendingHoldTransforms !== undefined) {
    data.pendingHoldTransforms = patch.pendingHoldTransforms;
  }
  if (patch.liveControlOverrides !== undefined) {
    data.liveControlOverrides = patch.liveControlOverrides;
  }
  if (patch.liveControlSeq !== undefined) data.liveControlSeq = patch.liveControlSeq;
}

export const stagePure = defineStagePure<{ readonly stageKernel: StageKernel }>({
  board: {
    ready: {
      renderBoardSeeded(_st, ev, data) {
        data.renderBoardsByProject = {
          ...data.renderBoardsByProject,
          [ev.projectId]: ev.snapshot,
        };
      },
      storeHydrated(_st, ev, data, kernels) {
        if (ev.openProjectId && !data.activeProjectId) {
          data.activeProjectId = ev.openProjectId;
        }
        const purgeId =
          data.holdTransformRoute?.projectId ?? (ev.isSessionDoc ? ev.openProjectId : null);
        const res = kernels.stageKernel.hydrateStores(
          data.overridesByProject,
          data.renderBoardsByProject,
          ev.overridesByProject,
          ev.renderBoardsByProject,
          purgeId,
        );
        data.overridesByProject = res.overridesByProject;
        data.renderBoardsByProject = res.renderBoardsByProject;
      },
      projectOpened(_st, ev, next, data, kernels) {
        data.activeProjectId = ev.projectId;
        data.docRevision += 1;
        data.heldAiParams = {};
        data.previewBaseline = null;
        data.loading = true;
        data.progressText = 'Opening project';
        data.progressDetail = 'Preparing workspace…';
        data.progressValue = 0.08;
        data.liveControlOverrides = {};
        data.holdTransformRoute = null;
        data.pendingHoldTransforms = {};
        data.loadedBranchKey = null;
        data.baseBook = null;
        data.entities = [];
        data.rects = {};
        data.nodeRects = {};
        data.instanceRects = {};
        data.colours = [];
        data.dotCount = 0;
        data.fps = 0;
        data.playtest = null;
        data.timelinePlaying = false;
        data.timelineTimeSeconds = null;
        data.timelineDirection = 'forward';
        data.activeDockLens = null;
        data.selectedTimelineItem = null;
        data.renderInspectorSections = [];
        data.runtimeLayers = [];
        data.lastCueFlash = null;
        data.morphAlpha = 0;
        data.canvases = [];
        data.activeCanvasId = null;
        data.authoringCanUndo = false;
        data.authoringCanRedo = false;
        if (ev.isSessionDoc) {
          data.overridesByProject = kernels.stageKernel.purgeSessionOverrides(
            data.overridesByProject,
            ev.projectId,
          );
        }
        return next['ready.idle']();
      },
      hostDetached(_st, ev, next, data) {
        if (ev.hostGeneration >= data.hostGeneration) {
          data.hasAuthoring = false;
          data.hostGeneration = ev.hostGeneration + 1;
          data.heldAiParams = {};
          data.previewBaseline = null;
        }
        return next['ready.idle']();
      },
      variationPicked(_st, ev, data, kernels) {
        if (!ev.projectId) return;
        data.docRevision += 1;
        const res = kernels.stageKernel.applyVariationPick(
          data.overridesByProject,
          ev.projectId,
          ev.project,
          ev.choiceId,
          ev.choiceUrl,
          ev.choiceLabel,
          ev.isSessionDoc,
        );
        data.overridesByProject = res.overridesByProject;
        if (res.switchedBranch) {
          data.loading = true;
          data.progressText = `Switching to ${res.switchedBranch.label}`;
          data.progressDetail =
            res.switchedBranch.baseKind === 'auto-image'
              ? 'Analyzing illustration into 3D primitives…'
              : 'Loading crafted 3D scene…';
          data.progressValue = res.switchedBranch.baseKind === 'auto-image' ? null : 0.15;
        }
      },
      'catalog/bookLoadStarted'(_st, ev, data) {
        data.loading = true;
        data.progressText = ev.progressText;
        data.progressDetail = ev.progressDetail ?? '';
        data.progressValue = ev.progressValue;
      },
      'catalog/bookLoadProgress'(_st, ev, data) {
        if (data.activeProjectId !== ev.projectId) return;
        data.loading = true;
        data.progressDetail = ev.detail;
        data.progressValue = ev.value;
      },
      bookLoaded(_st, ev, data, kernels) {
        if (ev.openProjectId !== ev.projectId) return;
        if (!data.activeProjectId) data.activeProjectId = ev.projectId;
        const ensured = kernels.stageKernel.ensureOverrides(
          data.overridesByProject,
          ev.projectId,
          ev.project,
        );
        data.overridesByProject = ensured.nextMap;
        const branchId = ev.branchId || ensured.overrides.activeBranchId || 'crafted';
        data.loadedBranchKey = `${ev.projectId}::${branchId}`;
        data.baseBook = ev.book;
        data.sceneIndex = ev.sceneIndex;
        data.progressDetail = 'Compiling stage on GPU…';
        data.progressValue = 0.7;
      },
      stageLoadProgress(_st, ev, data) {
        if (!data.loading) return;
        data.progressDetail = ev.detail;
        data.progressValue = ev.value;
      },
      stageLoaded(_st, ev, data) {
        data.loading = false;
        data.progressText = '';
        data.progressDetail = '';
        data.progressValue = null;
        data.sceneIndex = ev.sceneIndex;
        data.entities = [...ev.entities];
        data.rects = { ...data.rects, ...ev.rects };
        data.colours = [...ev.palette];
        data.dotCount = ev.dotCount;
      },
      rectsCaptured(_st, ev, data, kernels) {
        data.rects = kernels.stageKernel.reconcile(data.rects, ev.rects);
      },
      nodeRectsCaptured(_st, ev, data, kernels) {
        data.nodeRects = kernels.stageKernel.reconcile(data.nodeRects, ev.nodeRects);
      },
      instanceRectsCaptured(_st, ev, data, kernels) {
        data.instanceRects = kernels.stageKernel.reconcile(data.instanceRects, ev.instanceRects);
      },
      playtestSynced(_st, ev, data, kernels) {
        data.playtest = kernels.stageKernel.reconcile(data.playtest, ev.playtest);
        data.sceneIndex = ev.playtest.activeSceneIndex;
        const hasTimeline = Boolean(
          ev.playtest.timeline && ev.playtest.timeline.durationSeconds > 0,
        );
        if (!hasTimeline) {
          data.timelinePlaying = false;
          data.timelineTimeSeconds = null;
        } else if (!data.timelinePlaying) {
          data.timelineTimeSeconds = null;
        }
      },
      boardSnapshotted(_st, ev, data) {
        if (ev.hostGeneration !== data.hostGeneration) return;
        if (data.activeProjectId !== null && ev.projectId !== data.activeProjectId) return;
        data.docRevision += 1;
        data.renderBoardsByProject = {
          ...data.renderBoardsByProject,
          [ev.projectId]: ev.snapshot,
        };
      },
      synthesisProgress(_st, ev, data) {
        if (ev.done) {
          data.progressText = '';
          data.progressDetail = '';
          data.progressValue = null;
        } else {
          data.progressText = ev.label;
          data.progressDetail = ev.detail;
          data.progressValue = ev.value;
        }
      },
      inspectorUpdated(_st, ev, data, kernels) {
        data.renderInspectorSections = kernels.stageKernel.reconcileKeyed(
          data.renderInspectorSections,
          ev.sections,
          (sec) => sec.id,
        );
      },
      layersSynced(_st, ev, data, kernels) {
        data.runtimeLayers = kernels.stageKernel.reconcileKeyed(
          data.runtimeLayers,
          ev.layers,
          (layer) => layer.id,
        );
      },
      cueFlashed(_st, ev, data) {
        data.lastCueFlash = {
          cueId: ev.cueId,
          source: ev.source,
          seq: (data.lastCueFlash?.seq ?? 0) + 1,
        };
      },
      candidateMorphed(_st, ev, data) {
        data.morphAlpha = Number.isFinite(ev.t) ? Math.max(0, Math.min(1, ev.t)) : 0;
      },
      playToggled(_st, _ev, data) {
        data.playing = !data.playing;
      },
      timelinePlayToggled(_st, _ev, data) {
        const tl = data.playtest?.timeline;
        if (!tl || tl.durationSeconds <= 0) {
          data.timelinePlaying = false;
          data.timelineTimeSeconds = null;
          data.timelineDirection = 'forward';
          return;
        }
        data.timelinePlaying = !data.timelinePlaying;
        if (!data.timelinePlaying) {
          data.timelineDirection = 'forward';
        } else if (data.timelineTimeSeconds === null) {
          data.timelineTimeSeconds = tl.currentTimeSeconds;
        }
      },
      timelineSeeked(_st, ev, data) {
        data.timelinePlaying = false;
        data.timelineTimeSeconds = Math.max(0, ev.timeSeconds);
        data.timelineDirection = 'forward';
      },
      timelineTicked(_st, ev, data) {
        if (data.timelinePlaying) {
          data.timelineTimeSeconds = Math.max(0, ev.timeSeconds);
          if (ev.direction) data.timelineDirection = ev.direction;
          if (ev.ended) data.timelinePlaying = false;
        }
      },
      scopeRemapped(_st, ev, data, kernels) {
        const remapped = kernels.stageKernel.remapRects(data.rects, data.nodeRects, ev.idRemap);
        data.rects = remapped.rects;
        data.nodeRects = remapped.nodeRects;
      },
      dockLensChanged(_st, ev, data) {
        data.activeDockLens = ev.lens;
        if (ev.lens !== 'animate') data.selectedTimelineItem = null;
      },
      autoKeyToggled(_st, ev, data) {
        data.autoKey = typeof ev.enabled === 'boolean' ? ev.enabled : !data.autoKey;
      },
      doodleModeChanged(_st, ev, data) {
        if (ev.mode === 'stroke') data.activeDockLens = 'direct';
      },
      entitySelected(_st, ev, data) {
        data.inspectSelectionRev += 1;
        data.selectedTimelineItem = null;
        if (ev.hasTarget) {
          data.selectedStyleMixin = null;
        }
        if (!ev.hasTarget && ev.mode !== 'toggle') {
          data.selectedStyleMixin = null;
          data.computedByVirtId = {};
          data.renderInspectorSections = data.renderInspectorSections.filter(
            (sec) => sec.scope !== 'entity' && !sec.targetId,
          );
        }
      },
      canvasSelected(_st, _ev, data) {
        data.inspectSelectionRev += 1;
        data.selectedTimelineItem = null;
        data.selectedStyleMixin = null;
        data.computedByVirtId = {};
        data.renderInspectorSections = data.renderInspectorSections.filter(
          (sec) => sec.scope !== 'entity' && !sec.targetId,
        );
      },
      escapeApplied(_st, ev, data) {
        if (ev.kind === 'exitDoodleMode') {
          if (data.activeDockLens === 'direct') data.activeDockLens = null;
        } else if (ev.kind === 'clearTimelineSelection') {
          data.selectedTimelineItem = null;
        } else if (ev.kind === 'closeDockLens') {
          data.activeDockLens = null;
        } else if (ev.kind === 'clearStyleMixin') {
          data.selectedStyleMixin = null;
        }
      },
      previewToggled(_st, ev, data) {
        data.timelinePlaying = false;
        data.timelineTimeSeconds = null;
        data.activeDockLens = null;
        data.selectedTimelineItem = null;
        if (ev.enteringPreview) data.playing = true;
      },
      variantSaved(_st, ev, data, kernels) {
        data.docRevision += 1;
        applyMutationPatch(
          data,
          kernels.stageKernel.applyVariantSave(
            toMutationSlice(data),
            ev.projectId,
            ev.project,
            ev.label,
            ev.evId,
            ev.evAt,
            ev.isSessionDoc,
          ),
        );
      },
      variantRenamed(_st, ev, data, kernels) {
        data.docRevision += 1;
        applyMutationPatch(
          data,
          kernels.stageKernel.applyVariantRename(
            toMutationSlice(data),
            ev.projectId,
            ev.project,
            ev.variantId,
            ev.label,
            ev.evId,
            ev.evAt,
            ev.isSessionDoc,
          ),
        );
      },
      variantRemoved(_st, ev, data, kernels) {
        data.docRevision += 1;
        applyMutationPatch(
          data,
          kernels.stageKernel.applyVariantRemove(
            toMutationSlice(data),
            ev.projectId,
            ev.project,
            ev.variantId,
            ev.evId,
            ev.evAt,
            ev.isSessionDoc,
          ),
        );
      },
      entityVisibilityToggled(_st, ev, data, kernels) {
        data.docRevision += 1;
        applyMutationPatch(
          data,
          kernels.stageKernel.applyEntityVisibilityToggle(
            toMutationSlice(data),
            ev.projectId,
            ev.project,
            ev.entityId,
            ev.evId,
            ev.evAt,
            ev.isSessionDoc,
          ),
        );
      },
      entityDeleted(_st, ev, data, kernels) {
        data.docRevision += 1;
        applyMutationPatch(
          data,
          kernels.stageKernel.applyEntityDelete(
            toMutationSlice(data),
            ev.projectId,
            ev.project,
            ev.entityId,
            ev.evId,
            ev.evAt,
            ev.isSessionDoc,
          ),
        );
      },
      layerDepthAdjusted(_st, ev, data, kernels) {
        data.docRevision += 1;
        applyMutationPatch(
          data,
          kernels.stageKernel.applyLayerDepthAdjust(
            toMutationSlice(data),
            ev.projectId,
            ev.openProjectId,
            ev.project,
            ev.layerId,
            ev.depth,
            ev.evId,
            ev.evAt,
            ev.isSessionDoc,
          ),
        );
      },
      activePcPathChanged(_st, ev, data, kernels) {
        data.docRevision += 1;
        data.inspectSelectionRev += 1;
        data.liveControlOverrides = {};
        data.runtimeLayers = [];
        data.computedByVirtId = {};
        data.renderInspectorSections = data.renderInspectorSections.filter(
          (sec) => sec.scope !== 'entity' && !sec.targetId,
        );
        if (ev.path && ev.openProjectId) {
          data.overridesByProject = kernels.stageKernel.purgeSessionOverrides(
            data.overridesByProject,
            ev.openProjectId,
          );
        }
      },
      pcPagesLoaded(_st, ev, data, kernels) {
        if (ev.hasEntries && ev.openProjectId) {
          data.overridesByProject = kernels.stageKernel.purgeSessionOverrides(
            data.overridesByProject,
            ev.openProjectId,
          );
        }
      },
      holdTransformRouteSynced(_st, ev, data, kernels) {
        data.holdTransformRoute = ev.route;
        if (!ev.route) {
          data.pendingHoldTransforms = {};
        } else {
          data.overridesByProject = kernels.stageKernel.purgeSessionOverrides(
            data.overridesByProject,
            ev.route.projectId,
          );
        }
      },
      holdTransformSettled(_st, ev, data) {
        const entry = data.pendingHoldTransforms[ev.key];
        if (entry && entry.seq <= ev.seq) {
          const next = { ...data.pendingHoldTransforms };
          delete next[ev.key];
          data.pendingHoldTransforms = next;
        }
      },
      liveControlCommitted(_st, ev, data) {
        if (data.liveControlOverrides[ev.key]?.seq === ev.seq) {
          const next = { ...data.liveControlOverrides };
          delete next[ev.key];
          data.liveControlOverrides = next;
        }
      },
      inspectorControlReset(_st, ev, data) {
        const resetKey = `${ev.targetId ?? ''}|${ev.controlId}`;
        if (resetKey in data.liveControlOverrides) {
          const next = { ...data.liveControlOverrides };
          delete next[resetKey];
          data.liveControlOverrides = next;
        }
      },
      inspectorControlChanged(_st, ev, data, kernels) {
        data.docRevision += 1;
        applyMutationPatch(
          data,
          kernels.stageKernel.applyInspectorControlChange(
            toMutationSlice(data),
            ev.projectId,
            ev.project,
            {
              targetId: ev.targetId,
              controlId: ev.controlId,
              value: ev.value,
              coalesceKey: ev.coalesceKey,
              gesturePhase: ev.gesturePhase,
              id: ev.evId,
              at: ev.evAt,
            },
            ev.isSessionDoc,
          ),
        );
      },
      patchProposed(_st, ev, data, kernels) {
        data.docRevision += 1;
        applyMutationPatch(
          data,
          kernels.stageKernel.applyDesignerPatch(
            toMutationSlice(data),
            ev.projectId,
            ev.project,
            ev.patch,
            ev.paintings,
            ev.evId,
            ev.evAt,
            ev.isSessionDoc,
          ),
        );
      },
      aiPatchProposed(_st, ev, next, data, kernels) {
        const projectMatches =
          data.activeProjectId === null || ev.projectId === data.activeProjectId;
        const hostMatches = ev.hostGeneration === data.hostGeneration;
        const revMatches = ev.docRevision === data.docRevision;
        if (!projectMatches || !hostMatches || !revMatches) {
          data.lastRejectedAiPatchCallId = ev.callId;
          return next.stay();
        }
        data.docRevision += 1;
        if (ev.translatedPatch) {
          applyMutationPatch(
            data,
            kernels.stageKernel.applyDesignerPatch(
              toMutationSlice(data),
              ev.projectId,
              ev.project,
              ev.translatedPatch,
              ev.paintings,
              ev.evId,
              ev.evAt,
              ev.isSessionDoc,
            ),
          );
        }
        if (ev.hostPatch) {
          const cmd = kernels.stageKernel.filterAiHostPatchByLocks(
            ev.callId,
            ev.hostGeneration,
            ev.hostPatch,
            data.renderInspectorSections,
          );
          if (cmd) {
            return next['ready.applyingAiPatch']({ cmd });
          }
        }
        return next.stay();
      },
      wsCommandPatchProposed(_st, ev, next, data, kernels) {
        const projectMatches =
          data.activeProjectId === null || ev.projectId === data.activeProjectId;
        const hostMatches = ev.hostGeneration === data.hostGeneration;
        const revMatches = ev.docRevision === data.docRevision;
        if (!projectMatches || !hostMatches || !revMatches) {
          data.lastRejectedAiPatchCallId = ev.callId;
          return next.stay();
        }
        const filtered = kernels.stageKernel.filterAiHostPatchWithHold(
          ev.callId,
          ev.projectId,
          ev.hostGeneration,
          ev.proposal,
          data.renderInspectorSections,
          ev.draggingControls,
        );
        if (filtered.held.length > 0) {
          const nextHeld = { ...data.heldAiParams };
          for (const h of filtered.held) {
            nextHeld[h.key] = h;
          }
          data.heldAiParams = nextHeld;
        }
        if (filtered.cmd) {
          data.docRevision += 1;
          return next['ready.applyingAiPatch']({ cmd: filtered.cmd });
        }
        return next.stay();
      },
      controlDragReleased(_st, ev, next, data, kernels) {
        const entries = Object.entries(data.heldAiParams);
        if (entries.length === 0) return next.stay();
        const ctrlBare = ev.controlId.includes('.')
          ? (ev.controlId.split('.').pop() ?? ev.controlId)
          : ev.controlId;
        const remaining: Record<string, HeldAiParamEntry> = {};
        const setParams: Record<string, unknown> = {};
        let releasedCount = 0;
        for (const [k, item] of entries) {
          const bare = k.includes('.') ? (k.split('.').pop() ?? k) : k;
          const matchesControl = k === ev.controlId || bare === ev.controlId || bare === ctrlBare;
          if (!matchesControl) {
            remaining[k] = item;
            continue;
          }
          const sameHost = item.hostGeneration === data.hostGeneration;
          const sameProject =
            data.activeProjectId === null ||
            item.projectId === null ||
            item.projectId === data.activeProjectId;
          if (sameHost && sameProject) {
            setParams[k] = item.value;
            releasedCount += 1;
          }
        }
        data.heldAiParams = remaining;
        if (releasedCount === 0) return next.stay();
        const filtered = kernels.stageKernel.filterAiHostPatchWithHold(
          `drag-release:${ev.controlId}`,
          data.activeProjectId,
          data.hostGeneration,
          { setParams },
          data.renderInspectorSections,
        );
        if (filtered.cmd) {
          data.docRevision += 1;
          return next['ready.applyingAiPatch']({ cmd: filtered.cmd });
        }
        return next.stay();
      },
      variationPreviewRequested(_st, ev, next, data, kernels) {
        const projectMatches =
          data.activeProjectId === null ||
          ev.projectId === null ||
          ev.projectId === data.activeProjectId;
        const hostMatches = ev.hostGeneration === data.hostGeneration;
        if (!projectMatches || !hostMatches) {
          return next.stay();
        }
        if (!ev.patch) {
          const baseline = data.previewBaseline;
          data.previewBaseline = null;
          if (!baseline) return next.stay();
          return next['ready.applyingAiPatch']({
            cmd: {
              callId: 'variation-reset',
              hostGeneration: ev.hostGeneration,
              hydrateBaseline: baseline,
              setScene: null,
              setControls: [],
              setParams: [],
              fireCue: null,
            },
          });
        }
        if (ev.apply) {
          if (ev.docRevision !== data.docRevision) {
            return next.stay();
          }
          const baseline = data.previewBaseline;
          data.previewBaseline = null;
          const filtered = kernels.stageKernel.filterAiHostPatchWithHold(
            'variation-apply',
            ev.projectId,
            ev.hostGeneration,
            ev.patch,
            data.renderInspectorSections,
            [],
            baseline,
          );
          if (filtered.cmd) {
            data.docRevision += 1;
            return next['ready.applyingAiPatch']({ cmd: filtered.cmd });
          }
          return next.stay();
        }
        const prevBaseline = data.previewBaseline;
        if (!prevBaseline && ev.projectId) {
          data.previewBaseline = data.renderBoardsByProject[ev.projectId] ?? null;
        }
        const filtered = kernels.stageKernel.filterAiHostPatchWithHold(
          'variation-preview',
          ev.projectId,
          ev.hostGeneration,
          ev.patch,
          data.renderInspectorSections,
          [],
          prevBaseline,
        );
        if (filtered.cmd) {
          return next['ready.applyingAiPatch']({ cmd: filtered.cmd });
        }
        return next.stay();
      },
      cutoutAssetsProposed(_st, ev, next, data) {
        const hostMatches = ev.hostGeneration === data.hostGeneration;
        const projectMatches =
          ev.projectId === null ||
          data.activeProjectId === null ||
          ev.projectId === data.activeProjectId;
        const revMatches = ev.docRevision === data.docRevision;
        if (!hostMatches || !projectMatches || !revMatches) {
          return next.stay();
        }
        if (!ev.maskDataUrl && !ev.cutoutDataUrl) {
          return next.stay();
        }
        data.docRevision += 1;
        return next['ready.applyingCutout']({
          assets: {
            projectId: ev.projectId,
            hostGeneration: ev.hostGeneration,
            docRevision: ev.docRevision,
            maskDataUrl: ev.maskDataUrl,
            cutoutDataUrl: ev.cutoutDataUrl,
          },
        });
      },
      historyUndone(_st, ev, data, kernels) {
        data.docRevision += 1;
        applyMutationPatch(
          data,
          kernels.stageKernel.applyLocalHistory(
            toMutationSlice(data),
            ev.projectId,
            ev.project,
            'undo',
            null,
            ev.isSessionDoc,
          ),
        );
      },
      historyRedone(_st, ev, data, kernels) {
        data.docRevision += 1;
        applyMutationPatch(
          data,
          kernels.stageKernel.applyLocalHistory(
            toMutationSlice(data),
            ev.projectId,
            ev.project,
            'redo',
            null,
            ev.isSessionDoc,
          ),
        );
      },
      historyScrubbed(_st, ev, data, kernels) {
        data.docRevision += 1;
        applyMutationPatch(
          data,
          kernels.stageKernel.applyLocalHistory(
            toMutationSlice(data),
            ev.projectId,
            ev.project,
            'scrub',
            ev.cursor,
            ev.isSessionDoc,
          ),
        );
      },
      computedSynced(_st, ev, data, kernels) {
        if (ev.selectionRev !== null && ev.selectionRev < data.computedSelectionRev) {
          return;
        }
        if (ev.selectionRev !== null) {
          data.computedSelectionRev = ev.selectionRev;
        }
        data.computedByVirtId = kernels.stageKernel.reconcile(
          data.computedByVirtId,
          ev.byNodeId,
        );
      },
      pcDiagnosticsSynced(_st, ev, data, kernels) {
        data.pcDiagnostics = kernels.stageKernel.reconcile(data.pcDiagnostics, [...ev.diagnostics]);
      },
      mountedArtifactsSynced(_st, ev, data) {
        data.mountedArtifacts = ev.merge
          ? { ...data.mountedArtifacts, ...ev.artifacts }
          : { ...ev.artifacts };
      },
      previewViewportWidthSelected(_st, ev, data) {
        data.previewViewportWidth =
          typeof ev.widthPx === 'number' && Number.isFinite(ev.widthPx) && ev.widthPx > 0
            ? Math.round(ev.widthPx)
            : null;
      },
      docVariantToggled(_st, ev, next, data) {
        const name = ev.name.trim();
        if (!name) return next.stay();
        const idx = data.activeDocVariants.indexOf(name);
        if (idx >= 0) {
          data.activeDocVariants = data.activeDocVariants.filter((_, i) => i !== idx);
        } else {
          const base =
            ev.exclusivePeers && ev.exclusivePeers.length > 0
              ? data.activeDocVariants.filter((v) => !ev.exclusivePeers!.includes(v))
              : data.activeDocVariants;
          data.activeDocVariants = [...base, name];
        }
        return next.stay();
      },
    },
    properties: {
      'morphAlpha stays clamped in [0, 1]'(_before, after: StageSnapshot) {
        const a = after.boardData.morphAlpha;
        return Number.isFinite(a) && a >= 0 && a <= 1;
      },
    },
  },
  capabilities: {
    properties: {
      'capabilities never regresses from ready to unknown'(
        before: StageSnapshot,
        after: StageSnapshot,
      ) {
        if (before.capabilities.state === 'ready') {
          return after.capabilities.state === 'ready';
        }
        return true;
      },
    },
  },
  cutout: {
    properties: {
      'cutout settlement always returns cutout to idle'(
        _before,
        after: StageSnapshot,
        ev,
      ) {
        if (ev.type === 'runCutout.ok' || ev.type === 'runCutout.fail') {
          return after.cutout.state === 'idle';
        }
        if (ev.type === 'cutoutRequested') {
          return after.cutout.state === 'running';
        }
        return true;
      },
    },
  },
  exportJob: {
    properties: {
      'exportJob settlement always returns exportJob to idle'(
        _before,
        after: StageSnapshot,
        ev,
      ) {
        if (ev.type === 'runExport.ok' || ev.type === 'runExport.fail') {
          return after.exportJob.state === 'idle';
        }
        if (ev.type === 'exportRequested') {
          return after.exportJob.state === 'running';
        }
        return true;
      },
    },
  },
  sessionHistory: {
    properties: {
      'sessionHistory settlement always returns to idle'(
        _before,
        after: StageSnapshot,
        ev,
      ) {
        if (ev.type === 'runHistoryOp.ok' || ev.type === 'runHistoryOp.fail') {
          return after.sessionHistory.state === 'idle';
        }
        if (
          ev.type === 'sessionUndoRequested' ||
          ev.type === 'sessionRedoRequested' ||
          ev.type === 'sessionHistoryRestoreRequested'
        ) {
          return after.sessionHistory.state === 'busy';
        }
        return true;
      },
    },
  },
  snapshotBoot: {
    idle: {
      booted(_st, ev, next) {
        return ev.hasSessionClient && !ev.hasInitialSnapshot ? next.loading() : next.done();
      },
    },
    properties: {
      'snapshotBoot never reverts from done back to loading'(
        before: StageSnapshot,
        after: StageSnapshot,
      ) {
        if (before.snapshotBoot.state === 'done') {
          return after.snapshotBoot.state === 'done';
        }
        return true;
      },
    },
  },
  pcInterfaceSync: {
    root: {
      pcInterfaceRequested(_st, ev, next, data) {
        const sameEntry = data.hasFetched && ev.entry === data.lastEntry;
        const sameRev = ev.rev === 0 || ev.rev === data.lastRev;
        if (sameEntry && sameRev) return next.stay();
        data.hasFetched = true;
        data.lastEntry = ev.entry;
        data.lastRev = ev.rev;
        return next.fetching({ entry: ev.entry, rev: ev.rev });
      },
      pcInterfaceSynced(_st, ev, data, kernels) {
        data.pcInterface = kernels.stageKernel.reconcile(data.pcInterface, ev.pcInterface);
      },
    },
    idle: {
      booted(_st, ev, next, data) {
        if (!ev.hasSessionClient) return next.stay();
        data.hasFetched = true;
        data.lastEntry = ev.initialEntry;
        data.lastRev = ev.initialRev;
        return next.fetching({ entry: ev.initialEntry, rev: ev.initialRev });
      },
    },
    fetching: {
      'fetchPcInterface.ok'(_st, ev, next, data, kernels) {
        if (ev.pcInterface !== null) {
          data.pcInterface = kernels.stageKernel.reconcile(data.pcInterface, ev.pcInterface);
        }
        data.lastError = null;
        return next.idle();
      },
    },
    properties: {
      'fetchPcInterface completion always returns pcInterfaceSync to idle'(
        _before,
        after: StageSnapshot,
        ev,
      ) {
        if (ev.type === 'fetchPcInterface.ok' || ev.type === 'fetchPcInterface.fail') {
          return after.pcInterfaceSync.state === 'idle';
        }
        return true;
      },
    },
  },
  pcInspectSync: {
    root: {
      pcInspectRequested(_st, ev, next, data) {
        if (!ev.evalKey || ev.evalKey === data.lastEvalKey) return next.stay();
        data.lastEvalKey = ev.evalKey;
        data.pendingEntry = ev.entry;
        data.pendingVirtId = ev.virtId;
        data.pendingVariants = [...ev.activeVariants];
        data.pendingEnvironment = ev.environment;
        return next.inspecting({ evalKey: ev.evalKey });
      },
      pcInspectedSynced(_st, ev, data, kernels) {
        const prevNode = data.pcInspectedNode;
        const nextNode = ev.pcInspectedNode;
        if (
          prevNode &&
          nextNode &&
          prevNode.virtId === nextNode.virtId &&
          prevNode.revision > 0 &&
          nextNode.revision > 0 &&
          nextNode.revision < prevNode.revision
        ) {
          return;
        }
        data.pcInspectedNode = kernels.stageKernel.reconcile(prevNode, nextNode);
      },
    },
    idle: {
      entitySelected(_st, ev, data) {
        if (!ev.hasTarget && ev.mode !== 'toggle') {
          data.lastEvalKey = '';
          data.pcInspectedNode = null;
        }
      },
    },
    inspecting: {
      entitySelected(_st, ev, next, data) {
        if (!ev.hasTarget && ev.mode !== 'toggle') {
          data.lastEvalKey = '';
          data.pcInspectedNode = null;
          return next.idle();
        }
        return next.stay();
      },
      'inspectPcNode.ok'(_st, ev, next, data, kernels) {
        data.pcInspectedNode = kernels.stageKernel.reconcile(
          data.pcInspectedNode,
          ev.pcInspectedNode,
        );
        return next.idle();
      },
    },
    properties: {
      'pcInspectCleared always returns pcInspectSync to idle and clears inspected node'(
        _before,
        after: StageSnapshot,
        ev,
      ) {
        if (ev.type !== 'pcInspectCleared') return true;
        return (
          after.pcInspectSync.state === 'idle' &&
          after.pcInspectSyncData.pcInspectedNode === null &&
          after.pcInspectSyncData.lastEvalKey === ''
        );
      },
    },
  },
  pcStyleMixinSync: {
    root: {
      pcStyleMixinRequested(_st, ev, next, data) {
        if (!ev.styleKey || ev.styleKey === data.lastStyleKey) return next.stay();
        data.lastStyleKey = ev.styleKey;
        data.pendingEntry = ev.entry;
        data.pendingFile = ev.file;
        data.pendingName = ev.name;
        data.pendingVariants = [...ev.activeVariants];
        return next.inspecting({ styleKey: ev.styleKey });
      },
      pcStyleMixinInspectedSynced(_st, ev, data, kernels) {
        data.pcInspectedStyleMixin = kernels.stageKernel.reconcile(
          data.pcInspectedStyleMixin,
          ev.pcInspectedStyleMixin,
        );
      },
    },
    idle: {
      styleMixinSelected(_st, ev, data) {
        if (
          !ev.mixin ||
          data.pendingFile !== ev.mixin.file ||
          data.pendingName !== ev.mixin.name
        ) {
          data.lastStyleKey = '';
          data.pcInspectedStyleMixin = null;
        }
      },
      entitySelected(_st, ev, data) {
        if (ev.hasTarget || ev.mode !== 'toggle') {
          data.lastStyleKey = '';
          data.pcInspectedStyleMixin = null;
        }
      },
      escapeApplied(_st, ev, data) {
        if (ev.kind === 'clearStyleMixin') {
          data.lastStyleKey = '';
          data.pcInspectedStyleMixin = null;
        }
      },
    },
    inspecting: {
      styleMixinSelected(_st, ev, next, data) {
        if (
          !ev.mixin ||
          data.pendingFile !== ev.mixin.file ||
          data.pendingName !== ev.mixin.name
        ) {
          data.lastStyleKey = '';
          data.pcInspectedStyleMixin = null;
          return next.idle();
        }
        return next.stay();
      },
      entitySelected(_st, ev, next, data) {
        if (ev.hasTarget || ev.mode !== 'toggle') {
          data.lastStyleKey = '';
          data.pcInspectedStyleMixin = null;
          return next.idle();
        }
        return next.stay();
      },
      escapeApplied(_st, ev, next, data) {
        if (ev.kind === 'clearStyleMixin') {
          data.lastStyleKey = '';
          data.pcInspectedStyleMixin = null;
          return next.idle();
        }
        return next.stay();
      },
      'inspectPcStyleMixin.ok'(_st, ev, next, data, kernels) {
        data.pcInspectedStyleMixin = kernels.stageKernel.reconcile(
          data.pcInspectedStyleMixin,
          ev.pcInspectedStyleMixin,
        );
        return next.idle();
      },
    },
    properties: {
      'pcStyleMixinCleared always returns pcStyleMixinSync to idle and clears mixin'(
        _before,
        after: StageSnapshot,
        ev,
      ) {
        if (ev.type !== 'pcStyleMixinCleared') return true;
        return (
          after.pcStyleMixinSync.state === 'idle' &&
          after.pcStyleMixinSyncData.pcInspectedStyleMixin === null &&
          after.pcStyleMixinSyncData.lastStyleKey === ''
        );
      },
    },
  },
  views: {
    ui(reads) {
      return {
        coreMLAvailable: reads.capabilities.data.coreMLAvailable,
        cutoutRunning: reads.cutout.state.state === 'running',
        exportRunning: reads.exportJob.state.state === 'running',
        historyBusy: reads.sessionHistory.state.state === 'busy',
        pcInterfaceLoading: reads.pcInterfaceSync.state.state === 'fetching',
        pcInspectLoading: reads.pcInspectSync.state.state === 'inspecting',
        pcStyleMixinLoading: reads.pcStyleMixinSync.state.state === 'inspecting',
        pcInterface: reads.pcInterfaceSync.data.pcInterface,
        pcInspectedNode: reads.pcInspectSync.data.pcInspectedNode,
        pcInspectedStyleMixin: reads.pcStyleMixinSync.data.pcInspectedStyleMixin,
      };
    },
    slice(reads) {
      const b = reads.board.data;
      return {
        loading: b.loading,
        progressText: b.progressText,
        progressDetail: b.progressDetail,
        progressValue: b.progressValue,
        playing: b.playing,
        timelinePlaying: b.timelinePlaying,
        timelineTimeSeconds: b.timelineTimeSeconds,
        timelineDirection: b.timelineDirection,
        activeDockLens: b.activeDockLens,
        autoKey: b.autoKey,
        selectedTimelineItem: b.selectedTimelineItem,
        fps: b.fps,
        dotCount: b.dotCount,
        sceneIndex: b.sceneIndex,
        loadedBranchKey: b.loadedBranchKey,
        baseBook: b.baseBook,
        runtimePaintings: b.runtimePaintings ?? emptyPaintings(),
        entities: b.entities,
        rects: b.rects,
        nodeRects: b.nodeRects,
        instanceRects: b.instanceRects,
        colours: b.colours,
        overridesByProject: b.overridesByProject,
        renderBoardsByProject: b.renderBoardsByProject,
        playtest: b.playtest,
        renderInspectorSections: b.renderInspectorSections,
        runtimeLayers: b.runtimeLayers,
        lastCueFlash: b.lastCueFlash,
        morphAlpha: b.morphAlpha,
        rollMode: b.rollMode ?? 'explore15',
        coreMLAvailable: reads.capabilities.data.coreMLAvailable,
        cutoutBusy: reads.cutout.state.state === 'running',
        hasAuthoring: b.hasAuthoring,
        canvases: b.canvases,
        activeCanvasId: b.activeCanvasId,
        authoringCanUndo: b.authoringCanUndo,
        authoringCanRedo: b.authoringCanRedo,
        sessionHistory: b.sessionHistory,
        sessionHistoryCursor: b.sessionHistoryCursor,
        sessionCanUndo: b.sessionCanUndo,
        sessionCanRedo: b.sessionCanRedo,
        sessionSources: b.sessionSources,
        pcInterface: reads.pcInterfaceSync.data.pcInterface,
        pcInspectedNode: reads.pcInspectSync.data.pcInspectedNode,
        selectedStyleMixin: b.selectedStyleMixin,
        pcInspectedStyleMixin: reads.pcStyleMixinSync.data.pcInspectedStyleMixin,
        computedByVirtId: b.computedByVirtId,
        computedSelectionRev: b.computedSelectionRev,
        pcDiagnostics: b.pcDiagnostics,
        activeDocVariants: b.activeDocVariants,
        previewViewportWidth: b.previewViewportWidth,
        mountedArtifacts: b.mountedArtifacts,
        liveControlOverrides: b.liveControlOverrides,
        liveControlSeq: b.liveControlSeq,
        holdTransformRoute: b.holdTransformRoute,
        pendingHoldTransforms: b.pendingHoldTransforms,
      };
    },
    docToken(_st, b) {
      return {
        activeProjectId: b.activeProjectId,
        hostGeneration: b.hostGeneration,
        docRevision: b.docRevision,
        inspectSelectionRev: b.inspectSelectionRev,
        lastRejectedAiPatchCallId: b.lastRejectedAiPatchCallId,
      };
    },
    syncKeys(reads) {
      return {
        lastEntry: reads.pcInterfaceSync.data.lastEntry,
        lastRev: reads.pcInterfaceSync.data.lastRev,
        hasFetched: reads.pcInterfaceSync.data.hasFetched,
        lastEvalKey: reads.pcInspectSync.data.lastEvalKey,
        lastStyleKey: reads.pcStyleMixinSync.data.lastStyleKey,
      };
    },
  },
});
